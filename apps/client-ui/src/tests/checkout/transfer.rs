use super::*;

#[test]
fn draft_dialog_shows_the_reference_and_two_accessible_actions() {
    fn app() -> Element {
        rsx! { TransferDialog { number: "#D1234".to_string(), total: "MYR 500.00".to_string(), dismiss: |()| {} } }
    }
    let settings: Settings =
        toml::from_str(include_str!("../../../application.toml")).expect("portal settings");
    let mut dom = VirtualDom::new(app).with_root_context(settings);
    dom.rebuild_in_place();
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("Draft order #D1234"));
    assert!(html.contains("Order total MYR 500.00"));
    assert!(
        html.contains("Copy the message, open Instagram, and paste it into a DM to @zuzuroll.co.")
    );
    assert!(!html.contains("<textarea"));
    assert!(!html.contains("Message to send"));
    let copy = html.split("<button").nth(1).expect("copy action");
    let copy = copy.split("</button>").next().expect("copy button");
    assert!(copy.contains(r#"class="primary checkout-transfer-copy""#));
    assert!(copy.contains("<svg"));
    assert!(copy.contains("copy text"));

    let instagram = html.split("<a ").nth(1).expect("Instagram action");
    let instagram = instagram.split("</a>").next().expect("Instagram link");
    assert!(instagram.contains(r#"href="https://www.instagram.com/zuzuroll.co""#));
    assert!(instagram.contains(r#"aria-label="Open Instagram""#));
    assert!(instagram.contains(r#"rel="noopener noreferrer""#));
    assert!(instagram.contains("<svg"));
    assert!(!instagram.contains(">Open Instagram<"));
    assert_eq!(html.matches("<button").count(), 1);
    assert!(!html.contains("Message copied."));
}

#[tokio::test]
async fn a_transfer_only_convention_requires_an_email_and_submits_the_current_cart() {
    use crate::{
        api::tests::{catalogue, responses},
        pages::tests::{CHECKOUT, Screen, TestDocument, click, input, mounted, until},
    };
    use domain::dto::{ConventionPaymentMethod, ConventionQuoteLine};
    use serde_json::json;

    let mut catalogue = catalogue();
    catalogue.convention.id = "c94f1e30-1954-4e39-9e1c-9c66c162ce22".into();
    catalogue.convention.currency_code = "MYR".into();
    catalogue.payment_methods = vec![ConventionPaymentMethod::AlternativePayment];
    let mut cart = Cart::new(catalogue.convention.id.clone(), CHECKOUT.into());
    let variant = crate::tests::variant();
    cart.add(&variant, 2).expect("cart item");
    let quote = ConventionQuote {
        currency_code: "MYR".into(),
        items: vec![ConventionQuoteLine {
            variant_id: variant.id,
            quantity: 2,
            unit_price: "12.30".into(),
            line_total: "24.60".into(),
        }],
        subtotal: "24.60".into(),
        shipping: "0.00".into(),
        total: "24.60".into(),
    };
    let operation_id = "a2913eb5-722d-41a3-a521-632e7fa8cc9a";
    let secret = "ab".repeat(32);
    let email = "buyer@example.test";
    let document = TestDocument::new(vec![]);
    document.script_reply("\"action\":\"read\"", json!({"ok": true, "value": null}));
    document.script_reply(
        "\"action\":\"transfer\"",
        json!({
            "ok": true,
            "value": {
                "operation_id": operation_id,
                "secret": secret,
                "details": {"email": email, "note": "Pickup day 1"}
            }
        }),
    );
    document.script_reply(
        "\"action\":\"transfer_complete\"",
        json!({"ok": true, "value": null}),
    );
    let fixture = serde_json::to_string(&catalogue).expect("catalogue fixture");
    let quote_json = serde_json::to_string(&quote).expect("quote fixture");
    let ((), requests) = responses(
        &[
            (200, &fixture),
            (200, &quote_json),
            (200, &fixture),
            (200, r##"{"draft_number":"#D1234"}"##),
        ],
        async {
            let (mut dom, _) = mounted(
                Screen::Cart(catalogue, cart.checkout_id.clone()),
                cart,
                document.clone(),
            );
            let html = until(&mut dom, "For QR payment/transfer: click here").await;
            assert_transfer_only_checkout(&html);
            input(&mut dom, "checkout-email", "input", "invalid");
            until(&mut dom, "Enter a valid email address to continue.").await;
            click(&mut dom, "id", "checkout-transfer");
            assert!(!document.scripts.borrow().iter().any(|script| script.contains("\"action\":\"transfer\"")));
            input(&mut dom, "checkout-email", "input", email);
            input(&mut dom, "checkout-note", "input", "Pickup day 1");
            click(&mut dom, "id", "checkout-transfer");
            until(&mut dom, "Draft order #D1234").await;
            document.script_reply("navigator.clipboard.writeText", json!(false));
            click(&mut dom, "class", "primary checkout-transfer-copy");
            until(
                &mut dom,
                "Couldn’t copy the message. Send your draft order number to @zuzuroll.co on Instagram.",
            )
            .await;
            assert!(document.scripts.borrow().iter().any(|script| script.contains(
                r#"navigator.clipboard.writeText("Hi, we ordered through the convention site with this order number #D1234 what should I do next? My order total is MYR 24.60.")"#
            )));
        },
    )
    .await;
    assert_eq!(requests.len(), 4);
    let (headers, body) = requests[3].split_once("\r\n\r\n").expect("HTTP request");
    assert!(headers.starts_with("POST /v1/order/checkout/transfer "));
    assert!(
        headers
            .to_ascii_lowercase()
            .contains(&format!("authorization: bearer {secret}"))
    );
    let body: domain::dto::checkout::CreateTransferRequest =
        serde_json::from_str(body).expect("transfer request");
    assert_eq!(body.operation_id, operation_id);
    assert_eq!(body.email, email);
    assert_eq!(body.note.as_deref(), Some("Pickup day 1"));
    assert_eq!(body.items[0].quantity, 2);
    assert_eq!(body.items[0].expected_unit_price, 1230);
}

fn assert_transfer_only_checkout(html: &str) {
    assert!(html.contains("Confirmation email"));
    assert!(html.contains("We’ll add this email address to your draft order."));
    assert!(!html.contains("Your order confirmation will be sent to this email."));
    let payment_grid = html
        .split_once(r#"class="checkout-payment-methods">"#)
        .expect("payment grid")
        .1
        .split_once("</div>")
        .expect("payment grid closing tag")
        .0;
    assert_eq!(payment_grid.matches("<button").count(), 1);
    assert!(payment_grid.contains(r#"class="checkout-payment-button checkout-transfer""#));
    assert!(payment_grid.contains(r#"class="checkout-payment-marks""#));
    assert!(payment_grid.contains("<svg"));
    assert!(payment_grid.contains(" disabled"));
}
