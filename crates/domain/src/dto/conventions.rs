use super::PatchField;
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ConventionPaymentMethod {
    Stripe,
    Paypal,
    Promptpay,
    AlternativePayment,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CreateConvention {
    pub slug: String,
    pub name: String,
    pub logo_url: Option<String>,
    pub country_code: String,
    pub event_starts_on: String,
    pub event_ends_on: String,
    pub description_markdown: String,
    pub currency_code: String,
    pub payment_methods: Vec<ConventionPaymentMethod>,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct PatchConvention {
    #[serde(skip_serializing_if = "PatchField::is_missing")]
    pub name: PatchField<String>,
    #[serde(skip_serializing_if = "PatchField::is_missing")]
    pub logo_url: PatchField<String>,
    #[serde(skip_serializing_if = "PatchField::is_missing")]
    pub country_code: PatchField<String>,
    #[serde(skip_serializing_if = "PatchField::is_missing")]
    pub event_starts_on: PatchField<String>,
    #[serde(skip_serializing_if = "PatchField::is_missing")]
    pub event_ends_on: PatchField<String>,
    #[serde(skip_serializing_if = "PatchField::is_missing")]
    pub description_markdown: PatchField<String>,
    #[serde(skip_serializing_if = "PatchField::is_missing")]
    pub payment_methods: PatchField<Vec<ConventionPaymentMethod>>,
    #[serde(skip_serializing_if = "PatchField::is_missing")]
    pub preorder_enabled: PatchField<bool>,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ListConventionsQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub preorder_enabled: Option<bool>,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ListConventionVariantsQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ListConventionOrdersQuery {
    pub per_page: Option<u32>,
    pub cursor: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ConventionOrdersResponse {
    pub convention_name: String,
    pub items: Vec<ConventionOrderRow>,
    pub next_cursor: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ConventionOrderRow {
    pub id: String,
    pub customer_email: Option<String>,
    pub payment_amount: Option<String>,
    pub payment_currency: Option<String>,
    pub shopify: Option<ConventionShopifyReference>,
    pub payment_method: ConventionPaymentMethod,
    pub payment_reference: Option<ConventionPaymentReference>,
    pub status: ConventionOrderStatus,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ConventionShopifyReference {
    pub kind: ConventionShopifyReferenceKind,
    pub id: String,
    pub name: Option<String>,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConventionShopifyReferenceKind {
    Order,
    DraftOrder,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ConventionPaymentReference {
    pub kind: ConventionPaymentReferenceKind,
    pub value: String,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConventionPaymentReferenceKind {
    StripeSession,
    StripePaymentIntent,
    PaypalOrder,
    PaypalCapture,
    ShopifyDraftNumber,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConventionOrderStatus {
    RequiresAction,
    Processing,
    Unpaid,
    ReconciliationRequired,
    Completed,
    AwaitingTransfer,
    Pending,
    Authorized,
    PartiallyPaid,
    PartiallyRefunded,
    Voided,
    Paid,
    Refunded,
    Expired,
    Cancelled,
    Unknown,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ConventionVariantInput {
    pub shopify_product_id: String,
    pub shopify_variant_id: String,
    pub final_price: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReplaceConventionVariants {
    pub items: Vec<ConventionVariantInput>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PatchConventionVariants {
    pub changes: Vec<ConventionVariantChange>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConventionVariantChange {
    pub before: Option<ConventionVariantInput>,
    pub after: Option<ConventionVariantInput>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct ConventionDTO {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub logo_preview_url: Option<String>,
    pub logo_preview_url_expires_at: Option<String>,
    pub country_code: String,
    pub event_starts_on: String,
    pub event_ends_on: String,
    pub description_markdown: String,
    pub preorder_enabled: bool,
    pub currency_code: String,
    pub payment_methods: Vec<ConventionPaymentMethod>,
    pub created_at: String,
    pub updated_at: String,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct ConventionVariantDTO {
    pub inventory_policy: Option<super::CatalogueInventoryPolicy>,
    pub product_title: Option<String>,
    pub variant_title: Option<String>,
    pub sku: Option<String>,
    pub product_image: Option<super::CatalogueImage>,
    pub variant_image: Option<super::CatalogueImage>,
    pub id: String,
    pub convention_id: String,
    pub shopify_product_id: String,
    pub shopify_variant_id: String,
    pub final_price: String,
    pub created_at: String,
    pub updated_at: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ConventionListResponse {
    pub items: Vec<ConventionDTO>,
    pub page: u32,
    pub per_page: u32,
    pub has_next: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ConventionVariantListResponse {
    pub items: Vec<ConventionVariantDTO>,
    pub page: u32,
    pub per_page: u32,
    pub has_next: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ConventionVariantsResponse {
    pub items: Vec<ConventionVariantDTO>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct ConventionOptionsResponse {
    pub countries: Vec<String>,
    pub currencies: Vec<ConventionCurrencyOption>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct ConventionCurrencyOption {
    pub code: String,
    pub payment_methods: Vec<ConventionPaymentMethod>,
}
