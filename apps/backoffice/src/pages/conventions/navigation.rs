use crate::{components::Heading, route::Route};
use dioxus::prelude::*;

#[component]
pub(super) fn ReturnToList(message: String) -> Element {
    let navigator = use_navigator();
    use_effect(move || {
        navigator.replace(Route::Conventions {
            query: String::new(),
        });
    });
    rsx! { p { role: "status", "{message}" } }
}

#[component]
pub(super) fn ConventionHeader(title: String, id: String, orders_active: bool) -> Element {
    rsx! {
        Heading { title,
            back: rsx! {
                Link { to: Route::Conventions { query: String::new() }, class: "back-link",
                    aria_label: "Back to conventions", title: "Back to conventions", "<"
                }
            },
        }
        nav { class: "schedule-tabs", aria_label: "Convention sections",
            Link { to: Route::ConventionDetail { id: id.clone() },
                aria_current: (!orders_active).then_some("page"), "Details"
            }
            Link { to: Route::ConventionOrders { id, query: String::new() },
                aria_current: orders_active.then_some("page"), "Orders"
            }
        }
    }
}
