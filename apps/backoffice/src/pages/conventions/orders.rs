use super::{navigation::ConventionHeader, state::method_label};
use crate::{
    api,
    components::{DataTable, ErrorMessage, TableData},
    route::Route,
    session,
};
use dioxus::prelude::*;
use domain::dto::conventions::{
    ConventionOrderRow, ConventionOrderStatus, ConventionPaymentReferenceKind,
    ConventionShopifyReferenceKind, ListConventionOrdersQuery,
};
use std::collections::BTreeMap;

const MISSING: &str = "—";

#[component]
pub(super) fn Orders(id: String, query: String) -> Element {
    let cursor = query.strip_prefix("cursor=").map(str::to_owned);
    let request_id = id.clone();
    let mut load = use_resource(use_reactive((&cursor,), move |(cursor,)| {
        let id = request_id.clone();
        async move {
            let response = session::with_session(|| {
                api::conventions::orders(
                    &id,
                    ListConventionOrdersQuery {
                        per_page: None,
                        cursor: cursor.clone(),
                    },
                )
            })
            .await;
            (cursor, response)
        }
    }));
    let navigator = use_navigator();
    let mut prior_cursors = use_signal(BTreeMap::<String, Option<String>>::new);
    let previous = cursor
        .as_ref()
        .and_then(|value| prior_cursors.read().get(value).cloned());
    let response = load.read();
    let result = response
        .as_ref()
        .filter(|(requested, _)| requested == &cursor)
        .map(|(_, result)| result);
    let page = result.and_then(|result| result.as_ref().ok());
    let loading = load.pending() || result.is_none();
    let next = page
        .filter(|_| !loading)
        .and_then(|page| page.next_cursor.as_deref());
    let title = page.map_or_else(
        || "Convention orders".into(),
        |page| page.convention_name.clone(),
    );

    rsx! {
        ConventionHeader { title, id: id.clone(), orders_active: true }
        if loading {
            p { role: "status", "Loading convention orders…" }
        } else if let Some(Err(error)) = result {
            ErrorMessage { message: Some(error.to_string()) }
            button { r#type: "button", class: "ghost", onclick: move |_| load.restart(), "Retry loading" }
        } else if let Some(page) = page {
            if page.items.is_empty() {
                p { role: "status",
                    if cursor.is_some() || next.is_some() { "No orders on this page." }
                    else { "No orders for this convention." }
                }
            } else {
                {orders_table(&page.items)}
            }
        }
        if cursor.is_some() || next.is_some() {
            nav { class: "convention-actions", aria_label: "Order pages",
                if let Some(previous) = previous {
                    Link { to: orders_route(&id, previous.as_deref()), class: "button-link ghost", "Previous page" }
                } else if cursor.is_some() {
                    Link { to: orders_route(&id, None), class: "button-link ghost", "First page" }
                }
                if let Some(next) = next {
                    button { r#type: "button", class: "ghost", onclick: {
                        let next = next.to_owned();
                        move |_| {
                            prior_cursors.write().insert(next.clone(), cursor.clone());
                            navigator.push(orders_route(&id, Some(&next)));
                        }
                    }, "Next page" }
                }
            }
        }
    }
}

fn orders_route(id: &str, cursor: Option<&str>) -> Route {
    let mut url = reqwest::Url::parse("https://backoffice.invalid/").expect("static URL");
    if let Some(cursor) = cursor {
        url.query_pairs_mut().append_pair("cursor", cursor);
    }
    Route::ConventionOrders {
        id: id.to_owned(),
        query: url.query().unwrap_or_default().replace('+', "%20"),
    }
}

fn orders_table(items: &[ConventionOrderRow]) -> Element {
    rsx! {
        DataTable {
            table: TableData { headers: &["Customer email", "Total payment amount", "Payment currency", "Shopify order or draft", "Payment method", "Payment reference", "Order status"], rows: vec![] },
            table_class: "convention-table", class: "convention-orders-table", label: "Convention orders",
            caption: "Convention orders", caption_hidden: true,
            tbody {
                for row in items {
                    tr { key: "{row.id}",
                        td { "{row.customer_email.as_deref().unwrap_or(MISSING)}" }
                        td { class: "convention-order-amount", "{row.payment_amount.as_deref().unwrap_or(MISSING)}" }
                        td { "{row.payment_currency.as_deref().unwrap_or(MISSING)}" }
                        td {
                            if let Some(shopify) = &row.shopify {
                                span { class: "convention-label", "{shopify_label(shopify.kind)}" }
                                "{shopify.name.as_deref().unwrap_or(&shopify.id)}"
                            } else {
                                "{MISSING}"
                            }
                        }
                        td { "{method_label(row.payment_method)}" }
                        td {
                            if let Some(reference) = &row.payment_reference {
                                span { class: "convention-label", "{payment_reference_label(reference.kind)}" }
                                "{reference.value}"
                            } else {
                                "{MISSING}"
                            }
                        }
                        td { span { class: "convention-status", "{status_label(row.status)}" } }
                    }
                }
            }
        }
    }
}

fn shopify_label(kind: ConventionShopifyReferenceKind) -> &'static str {
    match kind {
        ConventionShopifyReferenceKind::Order => "Order",
        ConventionShopifyReferenceKind::DraftOrder => "Draft order",
    }
}

fn payment_reference_label(kind: ConventionPaymentReferenceKind) -> &'static str {
    match kind {
        ConventionPaymentReferenceKind::StripeSession => "Stripe session",
        ConventionPaymentReferenceKind::StripePaymentIntent => "Stripe payment intent",
        ConventionPaymentReferenceKind::PaypalOrder => "PayPal order",
        ConventionPaymentReferenceKind::PaypalCapture => "PayPal capture",
        ConventionPaymentReferenceKind::ShopifyDraftNumber => "Transfer draft",
    }
}

fn status_label(status: ConventionOrderStatus) -> &'static str {
    match status {
        ConventionOrderStatus::RequiresAction => "Requires action",
        ConventionOrderStatus::Processing => "Processing",
        ConventionOrderStatus::Unpaid => "Unpaid",
        ConventionOrderStatus::ReconciliationRequired => "Reconciliation required",
        ConventionOrderStatus::Completed => "Completed",
        ConventionOrderStatus::AwaitingTransfer => "Awaiting transfer",
        ConventionOrderStatus::Pending => "Pending",
        ConventionOrderStatus::Authorized => "Authorized",
        ConventionOrderStatus::PartiallyPaid => "Partially paid",
        ConventionOrderStatus::PartiallyRefunded => "Partially refunded",
        ConventionOrderStatus::Voided => "Voided",
        ConventionOrderStatus::Paid => "Paid",
        ConventionOrderStatus::Refunded => "Refunded",
        ConventionOrderStatus::Expired => "Expired",
        ConventionOrderStatus::Cancelled => "Cancelled",
        ConventionOrderStatus::Unknown => "Unknown",
    }
}

#[cfg(test)]
#[path = "../../tests/pages/conventions/orders.rs"]
mod tests;
