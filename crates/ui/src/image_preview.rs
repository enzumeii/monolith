use crate::dialog::use_native_dialog;
use dioxus::prelude::*;

#[component]
pub fn ImagePreview(
    src: String,
    alt: String,
    image_class: String,
    on_error: Option<EventHandler<()>>,
) -> Element {
    let mut open = use_signal(|| false);
    rsx! {
        button {
            r#type: "button",
            class: "image-preview-trigger",
            aria_label: "Enlarge {alt}",
            aria_haspopup: "dialog",
            onclick: move |_| open.set(true),
            img {
                class: image_class,
                src: "{src}",
                alt: "{alt}",
                loading: "lazy",
                onerror: move |_| {
                    if let Some(handler) = on_error {
                        handler(());
                    }
                },
            }
        }
        if open() {
            ExpandedImage { src: "{src}", alt: "{alt}", on_close: move |()| open.set(false) }
        }
    }
}

#[component]
fn ExpandedImage(src: String, alt: String, on_close: EventHandler<()>) -> Element {
    let (id, mounted) = use_native_dialog(true, true);
    rsx! {
        dialog {
            id,
            class: "image-preview",
            aria_label: "{alt} image preview",
            onmounted: move |_| mounted(()),
            oncancel: move |event| {
                event.prevent_default();
                on_close(());
            },
            img { src, alt }
        }
    }
}
