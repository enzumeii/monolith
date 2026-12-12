#![cfg(not(target_arch = "wasm32"))]

use std::rc::Rc;

use dioxus::{html::PlatformEventData, prelude::Event};

use crate::{
    api::tests::catalogue,
    pages::tests::{Screen, TestDocument, empty_cart, events, input, mounted},
};

#[tokio::test]
async fn catalogue_starts_description_previews_on_mount_and_disposes_them_on_drop() {
    let document = TestDocument::new(vec![]);
    let (dom, _) = mounted(
        Screen::Catalogue(catalogue()),
        empty_cart(),
        document.clone(),
    );
    let preview_script = include_str!("../../pages/catalogue-descriptions.js");
    assert!(
        !document
            .scripts
            .borrow()
            .iter()
            .any(|script| script == preview_script)
    );

    let grid = events::element_id(&dom, "catalogue-products");
    let event = Event::new(
        Rc::new(PlatformEventData::new(Box::new(()))) as Rc<dyn std::any::Any>,
        false,
    );
    dom.runtime().handle_event("mounted", event, grid);

    assert_eq!(
        document
            .scripts
            .borrow()
            .iter()
            .filter(|script| script.as_str() == preview_script)
            .count(),
        1
    );
    assert!(document.sent.borrow().is_empty());
    drop(dom);
    assert_eq!(
        document.sent.borrow().as_slice(),
        &[serde_json::Value::Null]
    );
}

#[tokio::test]
async fn catalogue_groups_variant_choices_behind_one_product_link_and_searches_nested_skus() {
    let mut data = catalogue();
    let mut second_variant = crate::tests::variant();
    second_variant.id = "gid://shopify/ProductVariant/2".into();
    second_variant.title = "Red / Small".into();
    second_variant.sku = Some("SHIRT-RED-S".into());
    data.products[0].variants.push(second_variant);
    data.products[0].featured_image = Some(domain::dto::CatalogueImage {
        url: "https://images.test/shirt.png".into(),
    });
    let (mut dom, _) = mounted(
        Screen::Catalogue(data),
        empty_cart(),
        TestDocument::new(vec![]),
    );
    let html = dioxus_ssr::render(&dom);
    assert_eq!(html.matches("class=\"panel portal-product\"").count(), 1);
    assert!(html.contains("2 variants"));
    assert!(html.contains(r#"aria-label="View variants for Shirt""#));
    assert!(html.contains(r#"href="/fair-a/products/1""#));
    assert!(html.contains("https://images.test/shirt.png"));
    assert!(html.contains("Soft cotton"));
    assert!(html.contains("Clothing"));
    assert!(html.contains(r#"placeholder="Name or description""#));
    assert!(!html.contains("SKU"));
    assert!(!html.contains("SHIRT-BL-L"));
    assert!(!html.contains("SHIRT-RED-S"));
    assert!(!html.contains("Add to cart"));
    assert!(!html.contains("quantity-"));
    assert!(!html.contains("USD 12.30"));
    input(&mut dom, "product-search", "input", "shirt-red-s");
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("1 products"));
    assert_eq!(html.matches("View variants for Shirt").count(), 1);
    assert_eq!(html.matches("class=\"panel portal-product\"").count(), 1);
}

#[tokio::test]
async fn catalogue_does_not_invent_product_routes_for_invalid_product_ids() {
    let mut data = catalogue();
    data.products[0].id = "gid://shopify/ProductVariant/1".into();
    let (dom, _) = mounted(
        Screen::Catalogue(data),
        empty_cart(),
        TestDocument::new(vec![]),
    );
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("Shirt"));
    assert!(html.contains("1 variant"));
    assert!(!html.contains("/fair-a/products/"));
    assert!(!html.contains("View variants"));
    assert!(!html.contains("Add to cart"));
    assert!(!html.contains("quantity-"));
}
