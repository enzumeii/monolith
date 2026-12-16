use super::{
    CompletionDraftStatus, CompletionFinancialStatus, CustomAttribute, PageInfo, ShopifyId,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TransferDraftsData {
    pub draft_orders: TransferDraftPage,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TransferDraftPage {
    pub edges: Vec<TransferDraftEdge>,
    pub page_info: PageInfo,
}

#[derive(Deserialize)]
pub(crate) struct TransferDraftEdge {
    pub cursor: String,
    pub node: TransferDraft,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TransferDraft {
    pub id: ShopifyId,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub status: CompletionDraftStatus,
    pub tags: Vec<String>,
    pub email: Option<String>,
    pub note2: Option<String>,
    pub order: Option<ConventionOrder>,
}

#[derive(Deserialize)]
pub(crate) struct ConventionOrderNodes {
    pub nodes: Vec<Option<ConventionOrderNode>>,
}

#[derive(Deserialize)]
#[serde(tag = "__typename")]
pub(crate) enum ConventionOrderNode {
    Order(ConventionOrder),
    DraftOrder(ConventionDraft),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConventionOrder {
    pub id: ShopifyId,
    pub name: String,
    pub display_financial_status: Option<CompletionFinancialStatus>,
    pub cancelled_at: Option<DateTime<Utc>>,
    pub email: Option<String>,
    #[serde(default)]
    pub custom_attributes: Vec<CustomAttribute>,
}

#[derive(Deserialize)]
pub(crate) struct ConventionDraft {
    pub id: ShopifyId,
    pub name: String,
    pub email: Option<String>,
    pub order: Option<ConventionOrder>,
}
