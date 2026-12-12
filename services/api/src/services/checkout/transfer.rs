use super::{conflict, purchase};
use crate::{
    client::{ClientError, ClientErrorKind, shopify::ShopifyClient},
    config::CheckoutSettings,
    error::{AppError, upstream},
    models::shopify::{CreateDraftOrderInput, DraftOrderLineItemInput, PageRequest, ShopifyId},
    repositories::conventions,
    validations,
};
use axum::http::StatusCode;
use domain::dto::{
    ConventionPaymentMethod,
    checkout::{CreateTransferRequest, TransferResponse},
};
use sha2::{Digest, Sha256};
use sqlx::PgPool;

pub(crate) async fn create(
    pool: &PgPool,
    settings: &CheckoutSettings,
    shopify: &ShopifyClient,
    request: &CreateTransferRequest,
    guest_hash: &[u8],
) -> Result<TransferResponse, AppError> {
    let request_bytes =
        serde_json::to_vec(request).map_err(|error| AppError::from(anyhow::Error::new(error)))?;
    let mut digest = Sha256::new();
    digest.update(guest_hash);
    digest.update(request_bytes);
    let tag = format!("qr-{}", hex::encode(&digest.finalize()[..16]));
    if let Some(draft) = find_draft(shopify, &tag).await {
        return Ok(draft);
    }

    let input = prepare(pool, settings, shopify, request, &tag).await?;
    let payload = shopify
        .create_draft_order(&input)
        .await
        .map_err(|error| pending().with_source(error))?;
    if !payload.user_errors.is_empty() {
        let error = ClientError::new(ClientErrorKind::Mutation {
            errors: payload.user_errors,
        });
        if payload.draft_order.is_none() {
            return Err(upstream(error));
        }
        return Err(pending().with_source(error));
    }
    let draft = payload.draft_order.ok_or_else(pending)?;
    if draft.id.number("DraftOrder").is_err() || !draft.tags.contains(&tag) {
        return Err(pending());
    }
    draft_response(draft.name).ok_or_else(pending)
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

async fn find_draft(shopify: &ShopifyClient, tag: &str) -> Option<TransferResponse> {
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
        .inspect_err(|_| tracing::warn!("Checking Shopify for an existing transfer draft failed"))
        .ok()?;
    page.nodes
        .into_iter()
        .filter(|draft| draft.tags.iter().any(|value| value == tag))
        .filter_map(|draft| draft.name)
        .find_map(draft_response)
}

fn draft_response(draft_number: String) -> Option<TransferResponse> {
    (draft_number.starts_with("#D") && draft_number.len() > 2)
        .then_some(TransferResponse { draft_number })
}

fn pending() -> AppError {
    AppError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "Your draft order could not be confirmed yet. Try the same cart again.",
    )
}
