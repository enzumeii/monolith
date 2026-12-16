use super::money;
use crate::{
    client::shopify::ShopifyClient,
    error::{AppError, upstream},
    models::{
        checkout::{Checkout, CheckoutPosition, PaymentState},
        conventions::{Convention, ConventionOrdersCursor},
        shopify::{
            CompletionDraftStatus, CompletionFinancialStatus, PageRequest, ShopifyId,
            convention_order::{
                ConventionDraft, ConventionOrder, ConventionOrderNode, TransferDraft,
                TransferDraftPage,
            },
        },
    },
    repositories,
    services::checkout::{self, correlation},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use domain::dto::{
    ConventionPaymentMethod,
    checkout::CheckoutStatus,
    conventions::{
        ConventionOrderRow, ConventionOrderStatus, ConventionOrdersResponse,
        ConventionPaymentReference, ConventionPaymentReferenceKind, ConventionShopifyReference,
        ConventionShopifyReferenceKind,
    },
};
use sqlx::PgPool;
use std::collections::HashMap;

const TRANSFER_TAG: &str = "alternative-payment";
const TRANSFER_NOTE: &str = "Amount to pay by QR/bank transfer: ";

pub(crate) async fn list(
    pool: &PgPool,
    shopify: Result<&ShopifyClient, AppError>,
    size: u16,
    cursor: ConventionOrdersCursor,
) -> Result<ConventionOrdersResponse, AppError> {
    let convention = super::get(pool, cursor.convention_id).await?;
    let limit = size + 1;
    let checkouts = repositories::checkout::convention_orders(
        pool,
        convention.id,
        cursor.checkout,
        u32::from(limit),
    )
    .await?;
    let shopify = shopify?;
    let drafts = if cursor.drafts_done || !distinct_convention_tag(&convention.slug) {
        None
    } else {
        let search = format!("tag:'{}' AND tag:'{TRANSFER_TAG}'", convention.slug);
        Some(
            shopify
                .convention_transfer_drafts(
                    &PageRequest {
                        first: limit,
                        after: cursor.draft.clone(),
                    },
                    &search,
                )
                .await
                .map_err(|error| upstream(error))?,
        )
    };
    let (selected, next_cursor) = select_page(&convention, checkouts, drafts, cursor, size)?;
    let mut ids = Vec::new();
    for selection in &selected {
        if let Selection::Online { order, draft, .. } = selection {
            for id in [order, draft].into_iter().flatten() {
                if !ids.contains(id) {
                    ids.push(id.clone());
                }
            }
        }
    }
    let nodes = if ids.is_empty() {
        HashMap::new()
    } else {
        shopify
            .convention_order_nodes(&ids)
            .await
            .map_err(|error| upstream(error))?
    };
    let items = selected
        .into_iter()
        .map(|selection| match selection {
            Selection::Online {
                checkout,
                order,
                draft,
            } => online_row(&checkout, order.as_ref(), draft.as_ref(), &nodes),
            Selection::Transfer(draft) => Ok(transfer_row(&draft, &convention.currency_code)),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ConventionOrdersResponse {
        convention_name: convention.name,
        items,
        next_cursor,
    })
}

enum Selection {
    Online {
        checkout: Box<Checkout>,
        order: Option<ShopifyId>,
        draft: Option<ShopifyId>,
    },
    Transfer(Box<TransferDraft>),
}

fn select_page(
    convention: &Convention,
    checkouts: Vec<Checkout>,
    drafts: Option<TransferDraftPage>,
    mut cursor: ConventionOrdersCursor,
    size: u16,
) -> Result<(Vec<Selection>, Option<String>), AppError> {
    let (edges, has_more_drafts) = drafts
        .map(|page| (page.edges, page.page_info.has_next_page))
        .unwrap_or_default();
    let mut drafts = edges.into_iter().peekable();
    let mut checkouts = checkouts.into_iter().peekable();
    let mut selected = Vec::with_capacity(usize::from(size));
    loop {
        while let Some(edge) = drafts.next_if(|edge| !belongs_to(&edge.node, convention)) {
            cursor.draft = Some(edge.cursor);
        }
        cursor.drafts_done = drafts.peek().is_none() && !has_more_drafts;
        if selected.len() == usize::from(size) || drafts.peek().is_none() && has_more_drafts {
            break;
        }
        let take_checkout = checkouts.peek().is_some_and(|checkout| {
            drafts
                .peek()
                .is_none_or(|edge| checkout.created_at >= edge.node.created_at)
        });
        if take_checkout {
            let checkout = checkouts.next().expect("selected checkout");
            cursor.checkout = Some(CheckoutPosition {
                created_at: checkout.created_at,
                id: checkout.id,
            });
            selected.push(Selection::Online {
                order: shopify_id(checkout.order_id.as_deref(), "Order"),
                draft: shopify_id(checkout.draft_id.as_deref(), "DraftOrder"),
                checkout: Box::new(checkout),
            });
        } else if let Some(edge) = drafts.next() {
            cursor.draft = Some(edge.cursor);
            selected.push(Selection::Transfer(Box::new(edge.node)));
        } else {
            break;
        }
    }
    let next = if checkouts.peek().is_some() || !cursor.drafts_done {
        let bytes = serde_json::to_vec(&cursor).map_err(anyhow::Error::from)?;
        Some(URL_SAFE_NO_PAD.encode(bytes))
    } else {
        None
    };
    Ok((selected, next))
}

fn distinct_convention_tag(slug: &str) -> bool {
    slug.len() < 40 && slug != TRANSFER_TAG && !is_transfer_marker(slug)
}

fn belongs_to(draft: &TransferDraft, convention: &Convention) -> bool {
    draft.tags.len() == 3
        && draft.created_at >= convention.created_at
        && draft.tags.iter().any(|tag| tag == &convention.slug)
        && draft.tags.iter().any(|tag| tag == TRANSFER_TAG)
        && draft
            .tags
            .iter()
            .filter(|tag| is_transfer_marker(tag))
            .count()
            == 1
}

fn is_transfer_marker(value: &str) -> bool {
    value
        .strip_prefix("qr-")
        .is_some_and(|hash| hash.len() == 32 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

fn shopify_id(value: Option<&str>, kind: &str) -> Option<ShopifyId> {
    let id = ShopifyId::new(value?).ok()?;
    id.number(kind).ok()?;
    Some(id)
}

fn online_row(
    checkout: &Checkout,
    order_id: Option<&ShopifyId>,
    draft_id: Option<&ShopifyId>,
    nodes: &HashMap<ShopifyId, ConventionOrderNode>,
) -> Result<ConventionOrderRow, AppError> {
    let draft = match draft_id.and_then(|id| nodes.get(id)) {
        Some(ConventionOrderNode::DraftOrder(draft)) => Some(draft),
        _ => None,
    };
    let direct_order = match order_id.and_then(|id| nodes.get(id)) {
        Some(ConventionOrderNode::Order(order)) => Some(order),
        _ => None,
    };
    let order = direct_order.or_else(|| {
        let linked = draft?.order.as_ref()?;
        order_id.is_none_or(|id| id == &linked.id).then_some(linked)
    });
    let method = if checkout.provider == "stripe" {
        ConventionPaymentMethod::Stripe
    } else {
        ConventionPaymentMethod::Paypal
    };
    let status = checkout::response_status(checkout, false);
    let money = correlation::payment_money(checkout)?
        .map(|money| {
            let minor = u64::try_from(money.minor).map_err(anyhow::Error::from)?;
            Ok::<_, anyhow::Error>((money::amount(minor, &money.currency)?, money.currency))
        })
        .transpose()?;
    Ok(ConventionOrderRow {
        id: checkout.id.to_string(),
        customer_email: first_present([
            checkout.customer_email.as_deref(),
            draft.and_then(|draft| draft.email.as_deref()),
            order.and_then(|order| order.email.as_deref()),
        ]),
        payment_amount: money.as_ref().map(|(amount, _)| amount.clone()),
        payment_currency: money.map(|(_, currency)| currency),
        shopify: online_shopify(order, order_id, draft, draft_id),
        payment_method: method,
        payment_reference: online_reference(checkout, direct_order, method),
        status: online_status(status, order),
    })
}

fn first_present(values: [Option<&str>; 3]) -> Option<String> {
    values
        .into_iter()
        .flatten()
        .find(|value| !value.trim().is_empty())
        .map(str::to_owned)
}

fn online_shopify(
    order: Option<&ConventionOrder>,
    order_id: Option<&ShopifyId>,
    draft: Option<&ConventionDraft>,
    draft_id: Option<&ShopifyId>,
) -> Option<ConventionShopifyReference> {
    if let Some(id) = order.map(|order| &order.id).or(order_id) {
        Some(shopify_reference(
            ConventionShopifyReferenceKind::Order,
            id,
            order.map(|order| order.name.as_str()),
        ))
    } else {
        Some(shopify_reference(
            ConventionShopifyReferenceKind::DraftOrder,
            draft_id?,
            draft.map(|draft| draft.name.as_str()),
        ))
    }
}

fn online_reference(
    checkout: &Checkout,
    order: Option<&ConventionOrder>,
    method: ConventionPaymentMethod,
) -> Option<ConventionPaymentReference> {
    use ConventionPaymentReferenceKind as Kind;
    let resource = checkout.provider_resource_id.as_ref()?;
    let (expected_key, verified_key, fallback, verified) =
        if method == ConventionPaymentMethod::Stripe {
            (
                correlation::STRIPE_SESSION_KEY,
                correlation::STRIPE_INTENT_KEY,
                Kind::StripeSession,
                Kind::StripePaymentIntent,
            )
        } else {
            (
                correlation::PAYPAL_ORDER_KEY,
                correlation::PAYPAL_CAPTURE_KEY,
                Kind::PaypalOrder,
                Kind::PaypalCapture,
            )
        };
    let verified_reference = order.and_then(|order| {
        let attributes = &order.custom_attributes;
        (checkout.payment_state == PaymentState::Paid
            && correlation::identity_matches(checkout, attributes)
            && correlation::unique_value(attributes, expected_key)
                .ok()
                .flatten()
                == Some(resource))
        .then(|| {
            correlation::unique_value(attributes, verified_key)
                .ok()
                .flatten()
        })
        .flatten()
    });
    Some(verified_reference.map_or_else(
        || ConventionPaymentReference {
            kind: fallback,
            value: resource.clone(),
        },
        |value| ConventionPaymentReference {
            kind: verified,
            value: value.to_owned(),
        },
    ))
}

fn online_status(status: CheckoutStatus, order: Option<&ConventionOrder>) -> ConventionOrderStatus {
    use ConventionOrderStatus as Status;
    let shopify = order.map(financial_status);
    match (status, shopify) {
        (_, Some(status @ (Status::Cancelled | Status::Refunded | Status::PartiallyRefunded))) => {
            status
        }
        (CheckoutStatus::Completed, Some(status))
            if !matches!(status, Status::Unknown | Status::Paid) =>
        {
            status
        }
        (CheckoutStatus::Completed, _) => Status::Completed,
        (CheckoutStatus::RequiresAction, _) => Status::RequiresAction,
        (CheckoutStatus::Processing, _) => Status::Processing,
        (CheckoutStatus::Unpaid, _) => Status::Unpaid,
        (CheckoutStatus::ReconciliationRequired, _) => Status::ReconciliationRequired,
    }
}

fn financial_status(order: &ConventionOrder) -> ConventionOrderStatus {
    use CompletionFinancialStatus as Financial;
    use ConventionOrderStatus as Status;
    if order.cancelled_at.is_some() {
        return Status::Cancelled;
    }
    match order.display_financial_status {
        Some(Financial::Pending) => Status::Pending,
        Some(Financial::Authorized) => Status::Authorized,
        Some(Financial::PartiallyPaid) => Status::PartiallyPaid,
        Some(Financial::PartiallyRefunded) => Status::PartiallyRefunded,
        Some(Financial::Voided) => Status::Voided,
        Some(Financial::Paid) => Status::Paid,
        Some(Financial::Refunded) => Status::Refunded,
        Some(Financial::Expired) => Status::Expired,
        None => Status::Unknown,
    }
}

fn transfer_row(draft: &TransferDraft, currency: &str) -> ConventionOrderRow {
    let amount = transfer_amount(draft.note2.as_deref(), currency);
    let payment_currency = amount.as_ref().map(|_| currency.to_owned());
    let (shopify, status) = if let Some(order) = &draft.order {
        (
            shopify_reference(
                ConventionShopifyReferenceKind::Order,
                &order.id,
                Some(&order.name),
            ),
            financial_status(order),
        )
    } else {
        let status = match draft.status {
            CompletionDraftStatus::Open | CompletionDraftStatus::InvoiceSent => {
                ConventionOrderStatus::AwaitingTransfer
            }
            CompletionDraftStatus::Completed => ConventionOrderStatus::Unknown,
        };
        (
            shopify_reference(
                ConventionShopifyReferenceKind::DraftOrder,
                &draft.id,
                Some(&draft.name),
            ),
            status,
        )
    };
    ConventionOrderRow {
        id: draft.id.as_ref().to_owned(),
        customer_email: first_present([
            draft.email.as_deref(),
            draft
                .order
                .as_ref()
                .and_then(|order| order.email.as_deref()),
            None,
        ]),
        payment_amount: amount,
        payment_currency,
        shopify: Some(shopify),
        payment_method: ConventionPaymentMethod::AlternativePayment,
        payment_reference: Some(ConventionPaymentReference {
            kind: ConventionPaymentReferenceKind::ShopifyDraftNumber,
            value: draft.name.clone(),
        }),
        status,
    }
}

fn transfer_amount(note: Option<&str>, currency: &str) -> Option<String> {
    let (code, amount) = note?
        .lines()
        .next()?
        .strip_prefix(TRANSFER_NOTE)?
        .split_once(' ')?;
    if code != currency {
        return None;
    }
    money::amount(money::minor(amount, code).ok()?, code).ok()
}

fn shopify_reference(
    kind: ConventionShopifyReferenceKind,
    id: &ShopifyId,
    name: Option<&str>,
) -> ConventionShopifyReference {
    ConventionShopifyReference {
        kind,
        id: id.as_ref().to_owned(),
        name: name.map(str::to_owned),
    }
}
