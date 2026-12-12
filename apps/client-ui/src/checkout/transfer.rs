use super::{browser, model};
use crate::{cart::Cart, config::Settings, icons::InstagramIcon};
use dioxus::prelude::*;
use domain::dto::ConventionQuote;
use ui::{ErrorMessage, LoadingMessage};

#[component]
pub(super) fn TransferControls(
    snapshot: Cart,
    quote: Option<ConventionQuote>,
    email: String,
    note: String,
    enabled: bool,
    allowed: bool,
    busy: Signal<bool>,
    submitting: Signal<bool>,
    children: Element,
) -> Element {
    let mut draft = use_signal(|| None::<(String, String)>);
    let mut error = use_signal(|| None::<String>);
    rsx! {
        div { class: "checkout-payment-methods",
            {children}
            if enabled {
                button {
                    id: "checkout-transfer",
                    class: "checkout-payment-button checkout-transfer",
                    disabled: !allowed || quote.is_none() || snapshot.items.is_empty(),
                    aria_disabled: *busy.read(),
                    onclick: move |_| {
                        if *busy.peek() || !allowed {
                            return;
                        }
                        let Some(quote) = quote.as_ref() else {
                            return;
                        };
                        let request = match model::transfer_request(&snapshot, quote, &email, &note) {
                            Ok(request) => request,
                            Err(message) => {
                                error.set(Some(message));
                                return;
                            }
                        };
                        error.set(None);
                        submitting.set(true);
                        busy.set(true);
                        let snapshot = snapshot.clone();
                        let total = format!("{} {}", quote.currency_code, quote.total);
                        spawn(async move {
                            let result = browser::transfer_draft(&snapshot, request).await;
                            submitting.set(false);
                            busy.set(false);
                            match result {
                                Ok(number) => draft.set(Some((number, total))),
                                Err(message) => error.set(Some(message)),
                            }
                        });
                    },
                    span { class: "checkout-payment-marks",
                        svg {
                            width: "26",
                            height: "26",
                            view_box: "0 0 24 24",
                            fill: "none",
                            stroke: "currentColor",
                            stroke_width: "1.7",
                            stroke_linecap: "round",
                            stroke_linejoin: "round",
                            "aria-hidden": "true",
                            "focusable": "false",
                            rect { x: "3", y: "3", width: "7", height: "7", rx: "1" }
                            rect { x: "14", y: "3", width: "7", height: "7", rx: "1" }
                            rect { x: "3", y: "14", width: "7", height: "7", rx: "1" }
                            path { d: "M6.5 6.5h.01m11-.01h.01m-11 11h.01M14 14h3v3h4v4h-4m4-7h.01M14 18v3" }
                        }
                    }
                    span { "For QR payment/transfer: click here" }
                }
            }
        }
        if *submitting.read() {
            LoadingMessage { message: "Creating your Shopify draft order…" }
        }
        ErrorMessage { message: error.read().clone() }
        if let Some((number, total)) = draft.read().clone() {
            TransferDialog { number, total, dismiss: move |()| draft.set(None) }
        }
    }
}

#[component]
fn TransferDialog(number: String, total: String, dismiss: Callback<()>) -> Element {
    let instagram_url = use_context::<Settings>().contact.instagram_url;
    let (id, mounted) = ui::use_native_dialog(true, true);
    let title_id = format!("{id}-title");
    let clipboard = format!(
        "Hi, we ordered through the convention site with this order number {number} what should I do next? My order total is {total}."
    );
    let mut copy_failed = use_signal(|| false);
    rsx! {
        dialog {
            id,
            class: "checkout-transfer-dialog",
            aria_labelledby: title_id.clone(),
            onmounted: move |_| mounted(()),
            oncancel: move |event| {
                event.prevent_default();
                dismiss(());
            },
            h2 { id: title_id, "Pay by QR code or bank transfer" }
            p { class: "checkout-transfer-number", "Draft order {number}" }
            p { "Order total {total}" }
            p { "Copy the message, open Instagram, and paste it into a DM to @zuzuroll.co." }
            div { class: "checkout-transfer-actions",
                button {
                    class: "primary checkout-transfer-copy",
                    onclick: move |_| {
                        let Ok(text) = serde_json::to_string(&clipboard) else {
                            return;
                        };
                        let mut result = document::eval(&format!(
                            "try {{ await navigator.clipboard.writeText({text}); dioxus.send(true); }} catch {{ dioxus.send(false); }}"
                        ));
                        spawn(async move {
                            copy_failed.set(!result.recv::<bool>().await.unwrap_or_default());
                        });
                    },
                    svg {
                        view_box: "0 0 24 24",
                        fill: "none",
                        stroke: "currentColor",
                        stroke_width: "1.8",
                        stroke_linecap: "round",
                        stroke_linejoin: "round",
                        "aria-hidden": "true",
                        "focusable": "false",
                        rect { x: "8", y: "8", width: "12", height: "12", rx: "2" }
                        path { d: "M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2" }
                    }
                    "copy text"
                }
                a {
                    class: "button-link checkout-transfer-instagram",
                    href: instagram_url,
                    aria_label: "Open Instagram",
                    target: "_blank",
                    rel: "noopener noreferrer",
                    InstagramIcon {}
                }
            }
            if *copy_failed.read() {
                p { role: "status", "Couldn’t copy the message. Send your draft order number to @zuzuroll.co on Instagram." }
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "../tests/checkout/transfer.rs"]
mod tests;
