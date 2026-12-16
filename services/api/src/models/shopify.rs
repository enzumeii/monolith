use super::Sku;
pub use crate::client::MutationUserError;
use crate::client::{ClientError, ClientErrorKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

pub(crate) mod convention_order;

pub use domain::dto::PageInfo;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Nodes<T> {
    pub nodes: Vec<T>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection<T> {
    pub nodes: Vec<T>,
    #[serde(serialize_with = "serialize_page_info")]
    pub page_info: PageInfo,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(transparent)]
pub struct ShopifyId(String);
impl ShopifyId {
    pub fn new(value: impl Into<String>) -> Result<Self, ClientError> {
        let value = value.into();
        let id = Self(value);
        if [
            "Location",
            "Product",
            "ProductVariant",
            "InventoryItem",
            "Order",
            "DraftOrder",
            "FulfillmentOrder",
            "FulfillmentOrderLineItem",
            "Fulfillment",
        ]
        .iter()
        .any(|kind| id.is_kind(kind))
        {
            Ok(id)
        } else {
            Err(ClientError::new(ClientErrorKind::InvalidInput(
                "invalid Shopify resource ID",
            )))
        }
    }
    pub(crate) fn require_kind(&self, kind: &str) -> Result<(), ClientError> {
        if self.is_kind(kind) {
            Ok(())
        } else {
            Err(ClientError::new(ClientErrorKind::InvalidInput(
                "wrong Shopify resource ID kind",
            )))
        }
    }
    pub(crate) fn number(&self, kind: &str) -> Result<u64, ClientError> {
        self.require_kind(kind)?;
        self.0
            .rsplit('/')
            .next()
            .and_then(|number| number.parse().ok())
            .filter(|number| *number > 0)
            .ok_or_else(|| {
                ClientError::new(ClientErrorKind::Protocol("invalid Shopify resource ID"))
            })
    }
    fn is_kind(&self, kind: &str) -> bool {
        self.0
            .strip_prefix(&format!("gid://shopify/{kind}/"))
            .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
    }
}
impl AsRef<str> for ShopifyId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProductStatus {
    Active,
    Draft,
    Archived,
    Unlisted,
}
impl ProductStatus {
    pub(crate) fn search_value(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Draft => "draft",
            Self::Archived => "archived",
            Self::Unlisted => "unlisted",
        }
    }
}
pub struct ListProductsRequest {
    pub location_id: ShopifyId,
    pub statuses: Vec<ProductStatus>,
}
pub struct OrdersByTagRequest {
    pub tags: Vec<String>,
}
pub struct InventoryDiscoveryRequest {
    pub location_id: ShopifyId,
}
pub struct ActivateInventoryRequest {
    pub inventory_item_id: ShopifyId,
    pub location_id: ShopifyId,
    pub idempotency_key: Uuid,
}

impl ListProductsRequest {
    pub(crate) fn variables(&self, page: &PageRequest) -> Result<Value, ClientError> {
        page.validate()?;
        self.location_id.require_kind("Location")?;
        let search = if self.statuses.is_empty() {
            None
        } else {
            Some(format!(
                "status:{}",
                self.statuses
                    .iter()
                    .map(|s| s.search_value())
                    .collect::<Vec<_>>()
                    .join(",")
            ))
        };
        Ok(
            json!({"locationId": self.location_id, "search": search, "after": page.after, "first": page.first}),
        )
    }
}
impl OrdersByTagRequest {
    pub(crate) fn variables(&self, page: &PageRequest) -> Result<Value, ClientError> {
        page.validate()?;
        let search = self.search()?;
        Ok(json!({"search": search, "after": page.after, "first": page.first}))
    }

    pub(crate) fn search(&self) -> Result<String, ClientError> {
        if self.tags.is_empty() || self.tags.iter().any(|tag| tag.trim().is_empty()) {
            return Err(ClientError::new(ClientErrorKind::InvalidInput(
                "order tag is empty",
            )));
        }
        Ok(self
            .tags
            .iter()
            .map(|tag| format!("tag:\"{}\"", escape_search(tag)))
            .collect::<Vec<_>>()
            .join(" AND "))
    }
}
impl InventoryDiscoveryRequest {
    pub(crate) fn variables(&self, page: &PageRequest) -> Result<Value, ClientError> {
        page.validate()?;
        self.location_id.require_kind("Location")?;
        Ok(json!({"locationId": self.location_id, "after": page.after, "first": page.first}))
    }
}
impl ActivateInventoryRequest {
    pub(crate) fn variables(&self) -> Result<Value, ClientError> {
        self.inventory_item_id.require_kind("InventoryItem")?;
        self.location_id.require_kind("Location")?;
        Ok(
            json!({"inventoryItemId": self.inventory_item_id, "locationId": self.location_id, "idempotencyKey": self.idempotency_key}),
        )
    }
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateDraftOrderInput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub line_items: Vec<DraftOrderLineItemInput>,
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub custom_attributes: Vec<CustomAttribute>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shipping_address: Option<MailingAddressInput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub billing_address: Option<MailingAddressInput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presentment_currency_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reserve_inventory_until: Option<chrono::DateTime<chrono::Utc>>,
    /// Identifies the draft; Shopify does not promise deduplication for this token.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_token: Option<String>,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftOrderLineItemInput {
    pub variant_id: ShopifyId,
    pub quantity: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price_override: Option<Money>,
}
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailingAddressInput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub company: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address1: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address2: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub city: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub province_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zip: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateDraftOrderData {
    pub draft_order_create: DraftOrderCreatePayload,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftOrderCreatePayload {
    #[serde(deserialize_with = "Option::deserialize")]
    pub draft_order: Option<DraftOrder>,
    pub user_errors: Vec<MutationUserError>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftOrder {
    pub id: ShopifyId,
    pub name: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub email: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub phone: Option<String>,
    pub tags: Vec<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub reserve_inventory_until: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Money {
    pub amount: String,
    pub currency_code: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoneyBag {
    pub shop_money: Money,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presentment_money: Option<Money>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct InventoryQuantity {
    pub name: String,
    pub quantity: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryLevel {
    pub id: String,
    pub is_active: bool,
    pub quantities: Vec<InventoryQuantity>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantInventory {
    pub inventory_level: Option<InventoryLevel>,
    #[serde(flatten)]
    pub metadata: InventoryMetadata,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pricing {
    pub price: Money,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Variant {
    pub title: String,
    pub sku: Option<Sku>,
    pub contextual_pricing: Pricing,
    pub inventory_item: VariantInventory,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Product {
    pub title: String,
    pub variants: Connection<Variant>,
    pub product_type: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Address {
    pub name: Option<String>,
    pub address1: Option<String>,
    pub address2: Option<String>,
    pub city: Option<String>,
    pub province_code: Option<String>,
    pub zip: Option<String>,
    pub country: Option<String>,
    pub country_code_v2: Option<String>,
    pub phone: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(from = "String", into = "String")]
pub enum OrderTransactionKind {
    Sale,
    Capture,
    Refund,
    Other(String),
}

impl From<String> for OrderTransactionKind {
    fn from(value: String) -> Self {
        if value.eq_ignore_ascii_case("SALE") {
            Self::Sale
        } else if value.eq_ignore_ascii_case("CAPTURE") {
            Self::Capture
        } else if value.eq_ignore_ascii_case("REFUND") {
            Self::Refund
        } else {
            Self::Other(value)
        }
    }
}

impl From<OrderTransactionKind> for String {
    fn from(value: OrderTransactionKind) -> Self {
        match value {
            OrderTransactionKind::Sale => "SALE".into(),
            OrderTransactionKind::Capture => "CAPTURE".into(),
            OrderTransactionKind::Refund => "REFUND".into(),
            OrderTransactionKind::Other(value) => value,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderTransaction {
    pub payment_id: Option<String>,
    pub gateway: Option<String>,
    pub kind: OrderTransactionKind,
    pub status: String,
    pub amount_set: MoneyBag,
    pub receipt_json: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    #[serde(default)]
    pub display_financial_status: Option<CompletionFinancialStatus>,
    #[serde(default, deserialize_with = "present_nullable")]
    pub cancelled_at: Option<Option<String>>,
    #[serde(default)]
    pub current_total_price_set: Option<MoneyBag>,
    #[serde(default)]
    pub total_outstanding_set: Option<MoneyBag>,
    pub tags: Vec<String>,
    #[serde(default)]
    pub custom_attributes: Vec<CustomAttribute>,
    pub id: ShopifyId,
    pub number: i64,
    pub phone: Option<String>,
    pub shipping_address: Option<Address>,
    pub transactions: Vec<OrderTransaction>,
    pub line_items: Connection<AccountingLineItem>,
    pub shipping_lines: Connection<AccountingShippingLine>,
    pub refunds: Vec<AccountingRefund>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountingLineItem {
    pub title: String,
    pub variant_title: Option<String>,
    pub sku: Option<Sku>,
    pub quantity: i64,
    pub original_unit_price_set: MoneyBag,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountingShippingLine {
    pub price_set: MoneyBag,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountingRefund {
    pub transactions: Connection<OrderTransaction>,
    pub refund_shipping_lines: Connection<AccountingRefundShippingLine>,
    pub refund_line_items: Connection<AccountingRefundLineItem>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountingRefundShippingLine {
    pub subtotal_amount_set: MoneyBag,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountingRefundLineItem {
    pub quantity: i64,
    pub subtotal_set: MoneyBag,
    pub line_item: AccountingLineItem,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaggedOrderLineItem {
    pub title: String,
    pub variant_title: Option<String>,
    pub sku: Option<Sku>,
    pub quantity: i64,
    pub original_unit_price_set: MoneyBag,
    pub product: Option<LineProduct>,
    pub variant: Option<LineVariant>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaggedOrder {
    pub line_items: Connection<TaggedOrderLineItem>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResourceReference {
    pub id: ShopifyId,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OrderTags {
    pub id: ShopifyId,
    pub tags: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProductSummary {
    pub id: ShopifyId,
    pub title: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VariantSummary {
    pub id: ShopifyId,
    pub title: String,
    pub product: ProductSummary,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct InventoryItemSummary {
    pub id: ShopifyId,
    pub sku: Option<Sku>,
    pub tracked: bool,
    pub variant: VariantSummary,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InventoryActivationCandidate {
    pub id: String,
    pub is_active: bool,
    pub quantities: Vec<InventoryQuantity>,
    pub item: InventoryItemSummary,
}
#[derive(Deserialize)]
pub struct ProductsData {
    pub products: Connection<Product>,
}
#[derive(Deserialize)]
pub struct OrdersData {
    pub orders: Connection<Order>,
}
#[derive(Deserialize)]
pub struct OrdersByTagData {
    pub orders: Connection<TaggedOrder>,
}
#[derive(Deserialize)]
pub struct InventoryData {
    #[serde(deserialize_with = "Option::deserialize")]
    pub location: Option<LocationInventory>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocationInventory {
    pub inventory_levels: Connection<InventoryActivationCandidate>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivationData {
    pub inventory_activate: Activation,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Activation {
    pub inventory_level: Option<InventoryLevel>,
    pub user_errors: Vec<MutationUserError>,
}
fn serialize_page_info<S: serde::Serializer>(
    page: &PageInfo,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeStruct;
    let mut fields = serializer.serialize_struct("PageInfo", 2)?;
    fields.serialize_field("hasNextPage", &page.has_next_page)?;
    fields.serialize_field("endCursor", &page.end_cursor)?;
    fields.end()
}

fn escape_search(value: &str) -> String {
    let mut escaped = String::new();
    for character in value.chars() {
        if matches!(character, '\\' | '"' | ':' | '(' | ')') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Measurement {
    pub weight: Option<Weight>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Weight {
    pub value: serde_json::Number,
    pub unit: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineVariant {
    pub inventory_item: InventoryMetadata,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryMetadata {
    pub unit_cost: Option<Money>,
    pub measurement: Measurement,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineProduct {
    pub product_type: String,
}
#[derive(Deserialize)]
pub struct LocationData {
    #[serde(deserialize_with = "Option::deserialize")]
    pub location: Option<ResourceReference>,
}

pub struct PageRequest {
    pub first: u16,
    pub after: Option<String>,
}
impl PageRequest {
    pub fn validate(&self) -> Result<(), ClientError> {
        validate_size(self.first)?;
        if self
            .after
            .as_ref()
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err(ClientError::new(ClientErrorKind::InvalidInput(
                "cursor is empty",
            )));
        }
        Ok(())
    }
}
impl<T> Connection<T> {
    pub fn validate_after(&self, after: Option<&str>) -> Result<(), ClientError> {
        if self.page_info.has_next_page
            && self
                .page_info
                .end_cursor
                .as_deref()
                .is_none_or(|next| next.trim().is_empty() || Some(next) == after)
        {
            return Err(ClientError::new(ClientErrorKind::Protocol(
                "next cursor is missing or did not progress",
            )));
        }
        Ok(())
    }
}
fn validate_size(first: u16) -> Result<(), ClientError> {
    if !(1..=250).contains(&first) {
        return Err(ClientError::new(ClientErrorKind::InvalidInput(
            "page size must be between 1 and 250",
        )));
    }
    Ok(())
}
pub(crate) mod catalogue;
pub(crate) mod convention_variant;
pub(crate) mod variant_nodes;

mod products;

impl<T> Connection<T> {
    pub(crate) fn into_complete_nodes(self) -> Result<Vec<T>, ClientError> {
        if self.page_info.has_next_page {
            return Err(ClientError::new(ClientErrorKind::Protocol(
                "nested connection exceeds report limit",
            )));
        }
        Ok(self.nodes)
    }
}

mod inventory;

#[derive(Deserialize)]
pub(crate) struct ReshipOrder {
    pub id: String,
    pub number: i64,
    #[serde(deserialize_with = "Option::deserialize")]
    pub email: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct OrdersPage<T> {
    pub orders: Connection<T>,
}
#[derive(Deserialize)]
pub(crate) struct OrderSummary {
    pub id: String,
    pub number: i64,
    #[serde(deserialize_with = "Option::deserialize")]
    pub email: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub customer: Option<CustomerName>,
    #[serde(rename = "shippingAddress", deserialize_with = "Option::deserialize")]
    pub shipping_address: Option<Address>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CustomerName {
    #[serde(deserialize_with = "Option::deserialize")]
    first_name: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    last_name: Option<String>,
}
impl CustomerName {
    pub(crate) fn full_name(&self) -> Option<String> {
        let name = [self.first_name.as_deref(), self.last_name.as_deref()]
            .into_iter()
            .flatten()
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        (!name.is_empty()).then_some(name)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ShippingOrder {
    pub id: String,
    pub email: Option<String>,
    #[serde(default, deserialize_with = "ShippingOrder::deserialize_weight")]
    pub total_weight: Option<u64>,
    pub shipping_address: Option<ShippingAddress>,
    pub shipping_lines: Nodes<ShippingLine>,
    pub line_items: Nodes<ShippingItem>,
}
#[derive(Deserialize)]
pub(crate) struct ShippingLine {
    pub code: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ShippingItem {
    pub title: String,
    pub sku: Option<String>,
    pub quantity: u64,
    pub original_unit_price_set: MoneyBag,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ShippingAddress {
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub name: Option<String>,
    pub address1: Option<String>,
    pub address2: Option<String>,
    pub city: Option<String>,
    pub province_code: Option<String>,
    pub zip: Option<String>,
    pub country: Option<String>,
    pub country_code_v2: Option<String>,
    pub phone: Option<String>,
}
#[derive(Deserialize)]
pub(crate) struct OrderData {
    #[serde(deserialize_with = "Option::deserialize")]
    pub order: Option<FulfillmentOrderHeader>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FulfillmentOrderHeader {
    pub fulfillment_orders: Connection<FulfillmentOrder>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FulfillmentOrder {
    pub id: String,
    pub status: String,
    pub supported_actions: Vec<SupportedAction>,
    pub line_items: Nodes<FulfillmentLine>,
}
#[derive(Deserialize)]
pub(crate) struct SupportedAction {
    pub action: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FulfillmentLine {
    pub id: String,
    pub remaining_quantity: u64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TagData {
    pub tags_add: Option<TagResult>,
    pub tags_remove: Option<TagResult>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TagResult {
    pub node: Option<ResourceReference>,
    pub user_errors: Vec<MutationUserError>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CreateData {
    pub fulfillment_create: CreateResult,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CreateResult {
    pub fulfillment: Option<ResourceReference>,
    pub user_errors: Vec<MutationUserError>,
}

impl TagResult {
    pub fn into_id(self) -> Result<String, ClientError> {
        if !self.user_errors.is_empty() {
            return Err(ClientError::new(ClientErrorKind::Mutation {
                errors: self.user_errors,
            }));
        }
        self.node
            .map(|node| node.id.as_ref().to_owned())
            .ok_or_else(|| ClientError::new(ClientErrorKind::Protocol("mutation result missing")))
    }
}
impl CreateResult {
    pub fn into_id(self) -> Result<String, ClientError> {
        TagResult {
            node: self.fulfillment,
            user_errors: self.user_errors,
        }
        .into_id()
    }
}

impl ShippingOrder {
    fn deserialize_weight<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<u64>, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Weight {
            Integer(u64),
            Text(String),
        }
        Option::<Weight>::deserialize(deserializer)?
            .map(|weight| match weight {
                Weight::Integer(value) => Ok(value),
                Weight::Text(value) => value.parse().map_err(serde::de::Error::custom),
            })
            .transpose()
    }
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompletionMoneyBag {
    pub presentment_money: Money,
}
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum DraftOrderSortKey {
    CreatedAt,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum CompletionDraftStatus {
    Open,
    InvoiceSent,
    Completed,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompletionDraft {
    pub id: ShopifyId,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    pub ready: bool,
    #[serde(default)]
    pub custom_attributes: Vec<CustomAttribute>,
    pub status: CompletionDraftStatus,
    #[serde(deserialize_with = "required_nullable")]
    pub order: Option<ResourceReference>,
    pub tags: Vec<String>,
    pub total_price_set: CompletionMoneyBag,
    #[serde(default)]
    pub reserve_inventory_until: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default)]
    pub line_items: Option<CheckoutDraftLines>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(deserialize_with = "required_nullable")]
    pub payment_terms: Option<Value>,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CheckoutDraftLines {
    pub nodes: Vec<CheckoutDraftLine>,
    pub page_info: CheckoutDraftPageInfo,
}
#[derive(Clone, Deserialize)]
pub(crate) struct CheckoutDraftLine {
    pub quantity: i64,
    #[serde(deserialize_with = "required_nullable")]
    pub variant: Option<ResourceReference>,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CheckoutDraftPageInfo {
    pub has_next_page: bool,
    #[serde(deserialize_with = "required_nullable")]
    #[serde(rename = "endCursor")]
    pub _end_cursor: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CompletionFinancialStatus {
    Pending,
    Authorized,
    PartiallyPaid,
    PartiallyRefunded,
    Voided,
    Paid,
    Refunded,
    Expired,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompletionOrder {
    pub id: ShopifyId,
    #[serde(default)]
    pub name: Option<String>,
    pub display_financial_status: CompletionFinancialStatus,
    #[serde(deserialize_with = "required_nullable")]
    pub cancelled_at: Option<String>,
    pub tags: Vec<String>,
    pub total_price_set: CompletionMoneyBag,
    #[serde(default)]
    pub total_outstanding_set: Option<CompletionMoneyBag>,
    #[serde(default)]
    pub transactions: Option<Vec<CompletionTransaction>>,
    #[serde(default)]
    pub custom_attributes: Vec<CustomAttribute>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DraftOrdersData {
    pub draft_orders: Connection<CompletionDraft>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompletionDraftData {
    #[serde(deserialize_with = "required_nullable")]
    pub draft_order: Option<CompletionDraft>,
}
#[derive(Deserialize)]
pub(crate) struct CompletionOrderData {
    #[serde(deserialize_with = "required_nullable")]
    pub order: Option<CompletionOrder>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompleteDraftData {
    pub draft_order_complete: CompleteDraftPayload,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompleteDraftPayload {
    #[serde(deserialize_with = "required_nullable")]
    pub draft_order: Option<CompletedDraft>,
    pub user_errors: Vec<MutationUserError>,
}
#[derive(Deserialize)]
pub(crate) struct CompletedDraft {
    pub id: ShopifyId,
    #[serde(deserialize_with = "required_nullable")]
    pub order: Option<ResourceReference>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomAttribute {
    pub key: String,
    pub value: String,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompletionTransaction {
    pub id: ShopifyId,
    pub gateway: String,
    pub kind: String,
    pub status: String,
    pub amount_set: CompletionMoneyBag,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecordCheckoutPaymentData {
    pub order_create_manual_payment: RecordCheckoutPaymentPayload,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecordCheckoutPaymentPayload {
    #[serde(deserialize_with = "required_nullable")]
    pub order: Option<ResourceReference>,
    pub user_errors: Vec<MutationUserError>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateOrderCustomAttributesData {
    pub order_update: RecordCheckoutPaymentPayload,
}
#[allow(
    clippy::option_option,
    reason = "Distinguish missing provider evidence from a present null"
)]
fn present_nullable<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(deserializer).map(Some)
}
fn required_nullable<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(deserializer)
}

#[cfg(test)]
#[path = "../tests/models/shopify.rs"]
mod tests;
