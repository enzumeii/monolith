use super::{browser, model};
use crate::{cart::Cart, config::Settings};
use dioxus::prelude::*;
use domain::dto::ConventionQuote;
use ui::{ErrorMessage, LoadingMessage};

#[component]
pub(super) fn TransferControls(
    snapshot: Cart,
    quote: Option<ConventionQuote>,
    note: String,
    enabled: bool,
    allowed: bool,
    busy: Signal<bool>,
    submitting: Signal<bool>,
) -> Element {
    let mut draft_number = use_signal(|| None::<String>);
    let mut error = use_signal(|| None::<String>);
    rsx! {
        if enabled {
            button {
                id: "checkout-transfer",
                class: "checkout-transfer",
                disabled: !allowed || quote.is_none() || snapshot.items.is_empty(),
                aria_disabled: *busy.read(),
                onclick: move |_| {
                    if *busy.peek() || !allowed {
                        return;
                    }
                    let Some(quote) = quote.as_ref() else {
                        return;
                    };
                    let request = match model::transfer_request(&snapshot, quote, &note) {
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
                    spawn(async move {
                        let result = browser::transfer_draft(&snapshot, request).await;
                        submitting.set(false);
                        busy.set(false);
                        match result {
                            Ok(number) => draft_number.set(Some(number)),
                            Err(message) => error.set(Some(message)),
                        }
                    });
                },
                "For QR payment/transfer: click here"
            }
        }
        if *submitting.read() {
            LoadingMessage { message: "Creating your Shopify draft order…" }
        }
        ErrorMessage { message: error.read().clone() }
        if let Some(number) = draft_number.read().clone() {
            TransferDialog { number, dismiss: move |()| draft_number.set(None) }
        }
    }
}

#[component]
fn TransferDialog(number: String, dismiss: Callback<()>) -> Element {
    let instagram_url = use_context::<Settings>().contact.instagram_url;
    let (id, mounted) = ui::use_native_dialog(true, true);
    let title_id = format!("{id}-title");
    let message_id = format!("{id}-message");
    let message = format!(
        "Hi, we ordered through the convention site with this order number {number} what should I do next?"
    );
    let clipboard = message.clone();
    let mut copy_feedback = use_signal(|| "");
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
            p { "Send this message to @zuzuroll.co on Instagram. The shop will confirm availability and send payment instructions." }
            label { r#for: message_id.clone(), "Message to send" }
            textarea { id: message_id, readonly: true, rows: "3", value: message }
            div { class: "checkout-transfer-actions",
                button { onclick: move |_| {
                    let Ok(text) = serde_json::to_string(&clipboard) else {
                        return;
                    };
                    let mut result = document::eval(&format!(
                        "try {{ await navigator.clipboard.writeText({text}); dioxus.send(true); }} catch {{ dioxus.send(false); }}"
                    ));
                    spawn(async move {
                        let copied = result.recv::<bool>().await.unwrap_or_default();
                        copy_feedback.set(if copied {
                            "Message copied."
                        } else {
                            "Select the message above to copy it manually."
                        });
                    });
                }, "copy text" }
                a {
                    class: "button-link primary",
                    href: instagram_url,
                    target: "_blank",
                    rel: "noopener noreferrer",
                    "Open Instagram"
                }
                button { onclick: move |_| dismiss(()), "Close" }
            }
            p { role: "status", "{copy_feedback}" }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "../tests/checkout/transfer.rs"]
mod tests;
