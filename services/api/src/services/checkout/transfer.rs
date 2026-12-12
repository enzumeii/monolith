use super::{authorize_guest, conflict, purchase};
use crate::{
    client::{ClientError, ClientErrorKind, shopify::ShopifyClient},
    config::CheckoutSettings,
    error::{AppError, upstream},
    models::shopify::{CreateDraftOrderInput, DraftOrderLineItemInput, PageRequest, ShopifyId},
    repositories::{
        conventions,
        transfer_checkouts::{self, TransferCheckout},
    },
    validations,
};
use axum::http::StatusCode;
use chrono::{Duration, Utc};
use domain::dto::{
    ConventionPaymentMethod,
    checkout::{CreateTransferRequest, TransferResponse},
};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

pub(crate) async fn create(
    pool: &PgPool,
    settings: &CheckoutSettings,
    shopify: &ShopifyClient,
    request: &CreateTransferRequest,
    guest_hash: &[u8],
) -> Result<TransferResponse, AppError> {
    let id = validations::checkout::id(&request.operation_id)?;
    let fingerprint = Sha256::digest(
        serde_json::to_vec(request).map_err(|error| AppError::from(anyhow::Error::new(error)))?,
    )
    .to_vec();
    let tag = format!("qr-{}", id.simple());
    if let Some(checkout) = transfer_checkouts::find(pool, id).await? {
        return recover(pool, shopify, id, checkout, &tag, guest_hash, &fingerprint).await;
    }

    let input = prepare(pool, settings, shopify, request, &tag).await?;
    let checkout = TransferCheckout {
        guest_secret_hash: guest_hash.to_vec(),
        owner_expires_at: Utc::now()
            + Duration::seconds(
                i64::try_from(settings.guest_recovery_secs)
                    .map_err(|_| conflict("Invalid checkout recovery duration"))?,
            ),
        request_fingerprint: fingerprint,
        line_fingerprint: line_fingerprint(
            input
                .line_items
                .iter()
                .map(|line| (line.variant_id.as_ref(), i64::from(line.quantity))),
        ),
        draft_number: None,
    };
    if !transfer_checkouts::claim(pool, id, &checkout).await? {
        let existing = transfer_checkouts::find(pool, id)
            .await?
            .ok_or_else(pending)?;
        return recover(
            pool,
            shopify,
            id,
            existing,
            &tag,
            guest_hash,
            &checkout.request_fingerprint,
        )
        .await;
    }

    let payload = shopify
        .create_draft_order(&input)
        .await
        .map_err(|error| pending().with_source(error))?;
    if !payload.user_errors.is_empty() {
        let error = ClientError::new(ClientErrorKind::Mutation {
            errors: payload.user_errors,
        });
        if payload.draft_order.is_none() {
            transfer_checkouts::remove_rejected(pool, id).await?;
            return Err(upstream(error));
        }
        return Err(pending().with_source(error));
    }
    let draft = payload.draft_order.ok_or_else(pending)?;
    if draft.id.number("DraftOrder").is_err() || !draft.tags.contains(&tag) {
        return Err(pending());
    }
    finish(pool, id, draft.name).await
}

async fn prepare(
    pool: &PgPool,
    settings: &CheckoutSettings,
    shopify: &ShopifyClient,
    request: &CreateTransferRequest,
    tag: &str,
) -> Result<CreateDraftOrderInput, AppError> {
    let convention_id = validations::checkout::id(&request.convention_id)?;
    let method = ConventionPaymentMethod::AlternativePayment;
    let convention = conventions::find(pool, convention_id)
        .await?
        .ok_or_else(|| conflict("Convention is unavailable"))?;
    if !convention.preorder_enabled || !convention.methods()?.contains(&method) {
        return Err(conflict(
            "Alternative payment is unavailable for this convention",
        ));
    }
    if request.expected_currency != convention.currency_code {
        return Err(conflict("Convention currency changed; refresh the cart"));
    }
    let selected = conventions::variants(pool, convention_id).await?;
    let (items, total) =
        purchase::prepare_items(&request.items, &selected, &convention.currency_code, method)?;
    purchase::validate_stock(settings, shopify, &items, true).await?;

    let line_items = items
        .into_iter()
        .map(|item| {
            Ok(DraftOrderLineItemInput {
                variant_id: ShopifyId::new(&item.shopify_variant_id)
                    .map_err(|error| upstream(error))?,
                quantity: i32::try_from(item.quantity).map_err(|_| conflict("Invalid quantity"))?,
                price_override: None,
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    let currency = &convention.currency_code;
    let amount = purchase::amount(total, currency)?;
    let mut note = format!("Amount to pay by QR/bank transfer: {currency} {amount}");
    if let Some(customer_note) = &request.note {
        note.push_str("\n\nCustomer note:\n");
        note.push_str(customer_note);
    }
    Ok(CreateDraftOrderInput {
        line_items,
        tags: vec![
            convention.slug.chars().take(40).collect(),
            "alternative-payment".into(),
            tag.to_owned(),
        ],
        note: Some(note),
        email: Some(request.email.clone()),
        ..Default::default()
    })
}

async fn recover(
    pool: &PgPool,
    shopify: &ShopifyClient,
    id: Uuid,
    checkout: TransferCheckout,
    tag: &str,
    guest_hash: &[u8],
    fingerprint: &[u8],
) -> Result<TransferResponse, AppError> {
    authorize_guest(
        &checkout.guest_secret_hash,
        guest_hash,
        checkout.owner_expires_at,
    )?;
    if checkout.request_fingerprint != fingerprint {
        return Err(conflict(
            "Checkout operation was used with different purchase details",
        ));
    }
    if let Some(draft_number) = checkout.draft_number {
        return Ok(TransferResponse { draft_number });
    }

    let page = shopify
        .draft_orders(
            PageRequest {
                first: 2,
                after: None,
            },
            Some(&format!("tag:'{tag}'")),
            None,
        )
        .await
        .map_err(|error| pending().with_source(error))?;
    let mut matches = page
        .nodes
        .into_iter()
        .filter(|draft| draft.tags.iter().any(|value| value == tag));
    let draft = matches.next().ok_or_else(pending)?;
    if matches.next().is_some() || page.page_info.has_next_page {
        return Err(pending());
    }
    let lines = draft.line_items.ok_or_else(pending)?;
    if lines.page_info.has_next_page {
        return Err(pending());
    }
    let variants = lines
        .nodes
        .iter()
        .map(|line| {
            line.variant
                .as_ref()
                .map(|variant| (variant.id.as_ref(), line.quantity))
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(pending)?;
    if line_fingerprint(variants) != checkout.line_fingerprint {
        return Err(pending());
    }
    finish(pool, id, draft.name.ok_or_else(pending)?).await
}

async fn finish(
    pool: &PgPool,
    id: Uuid,
    draft_number: String,
) -> Result<TransferResponse, AppError> {
    if !draft_number.starts_with("#D")
        || draft_number.len() <= 2
        || !transfer_checkouts::save(pool, id, &draft_number).await?
    {
        return Err(pending());
    }
    Ok(TransferResponse { draft_number })
}

fn line_fingerprint<'a>(lines: impl IntoIterator<Item = (&'a str, i64)>) -> Vec<u8> {
    let mut lines: Vec<_> = lines.into_iter().collect();
    lines.sort_unstable();
    let mut hash = Sha256::new();
    for (id, quantity) in lines {
        hash.update(id.as_bytes());
        hash.update([0]);
        hash.update(quantity.to_be_bytes());
    }
    hash.finalize().to_vec()
}

fn pending() -> AppError {
    AppError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "Your draft order could not be confirmed yet. Try the same cart again to check its status.",
    )
}
