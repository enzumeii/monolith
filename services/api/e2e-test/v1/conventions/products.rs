use super::*;

// Scenarios: one bounded nodes read, saved-only selection, full grouping, current
// public metadata, trusted persisted prices, tracked ACTIVE eligibility, missing
// nodes, DENY stock cap and CONTINUE zero/negative stock, and malformed wire data.
#[tokio::test]
async fn products_are_selected_current_grouped_and_use_only_saved_prices() {
    let f = fixture().await;
    let (id, slug) = event(&f).await;
    for (number, price) in [
        (2, "12.99"),
        (3, "20"),
        (4, "1"),
        (5, "2"),
        (6, "3"),
        (7, "4"),
        (8, "5"),
    ] {
        select(&f, id, number, price).await;
    }
    let mut draft = live(6, 3, "DENY");
    draft["product"]["status"] = json!("DRAFT");
    draft["inventoryQuantity"] = Value::Null;
    let mut untracked = live(7, 3, "DENY");
    untracked["inventoryItem"]["tracked"] = json!(false);
    untracked["inventoryQuantity"] = Value::Null;
    let wire = nodes(vec![
        live(2, 4, "DENY"),
        live(3, 0, "DENY"),
        live(4, -2, "CONTINUE"),
        Value::Null,
        draft,
        untracked,
        live(8, 3000, "DENY"),
    ]);
    let (c, upstream) = common::client_with_upstream_script(vec![wire], "http").await;
    let body = get(&c, &format!("{URI}/{slug}/products")).await;
    assert_eq!(body["convention"]["currency_code"], "THB");
    assert_eq!(body["payment_methods"], json!(["stripe"]));
    assert!(body["convention"].get("payment_methods").is_none());
    assert_eq!(body["products"].as_array().unwrap().len(), 1);
    let product = &body["products"][0];
    assert_eq!(product["title"], "Fresh title");
    assert_eq!(product["description"], "Fresh description");
    assert_eq!(product["product_type"], "Print");
    assert_eq!(product["variants"].as_array().unwrap().len(), 4);
    let variants = &product["variants"];
    assert_eq!(variants[0]["id"], gid(2));
    assert_eq!(variants[0]["final_price"], "12.99");
    assert_eq!(variants[0]["max_quantity"], 4);
    assert_eq!(
        variants[0]["selected_options"],
        json!([{"name":"Color","value":"Blue"}])
    );
    assert_eq!(variants[1]["max_quantity"], 0);
    assert_eq!(variants[2]["available_quantity"], -2);
    assert_eq!(variants[2]["max_quantity"], 999);
    assert_eq!(variants[3]["max_quantity"], 999);
    let text = body.to_string();
    for key in ["contextualPricing", "unit_cost", "created_at", "logo_url"] {
        assert!(!text.contains(key), "{key}");
    }
    let requests = upstream.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["operationName"], "VariantNodes");
    assert_eq!(
        requests[0]["variables"]["ids"],
        json!((2..=8).map(gid).collect::<Vec<_>>())
    );
    assert!(!requests[0]["query"].as_str().unwrap().contains("mutation"));
}

#[tokio::test]
async fn empty_selected_catalogue_does_not_require_shopify() {
    let f = fixture().await;
    let (_, slug) = event(&f).await;
    let c = common::client().await;
    let result = get(&c, &format!("{URI}/{slug}/products")).await;
    assert_eq!(result["products"], json!([]));
}

pub(super) fn malformed_nodes() -> Vec<Value> {
    let good = live(2, 10, "DENY");
    let mut replies = vec![
        json!({}),
        json!({"nodes":null}),
        json!({"nodes":false}),
        nodes(vec![]),
        nodes(vec![good.clone(), good.clone()]),
    ];
    for (path, value) in [
        (vec!["id"], json!(gid(3))),
        (vec!["id"], json!("gid://shopify/Order/2")),
        (vec!["__typename"], json!("Product")),
        (vec!["inventoryPolicy"], json!("UNKNOWN")),
        (vec!["inventoryQuantity"], Value::Null),
        (vec!["inventoryQuantity"], json!(1.2)),
        (vec!["inventoryQuantity"], json!("3")),
        (vec!["product", "id"], json!("bad")),
        (vec!["product", "status"], json!("UNKNOWN")),
        (vec!["image"], json!({})),
        (vec!["product", "featuredImage"], json!({})),
        (vec!["selectedOptions"], json!([{"name":"Size"}])),
    ] {
        let mut bad = good.clone();
        let mut cursor = &mut bad;
        for key in &path[..path.len() - 1] {
            cursor = &mut cursor[*key];
        }
        cursor[path[path.len() - 1]] = value;
        replies.push(nodes(vec![bad]));
    }
    for key in [
        "__typename",
        "id",
        "title",
        "sku",
        "image",
        "selectedOptions",
        "inventoryPolicy",
        "inventoryQuantity",
        "inventoryItem",
        "product",
    ] {
        let mut bad = good.clone();
        bad.as_object_mut().unwrap().remove(key);
        replies.push(nodes(vec![bad]));
    }
    for key in [
        "id",
        "title",
        "description",
        "productType",
        "featuredImage",
        "status",
    ] {
        let mut bad = good.clone();
        bad["product"].as_object_mut().unwrap().remove(key);
        replies.push(nodes(vec![bad]));
    }
    replies
}

#[tokio::test]
async fn malformed_complete_batch_never_becomes_partial_catalogue_or_quote() {
    let f = fixture().await;
    let (id, slug) = event(&f).await;
    select(&f, id, 2, "12.99").await;
    let replies = malformed_nodes();
    let mut both = Vec::new();
    for reply in &replies {
        both.push(reply.clone());
        both.push(reply.clone());
    }
    let (c, upstream) = common::client_with_upstream_script(both, "http").await;
    for _ in replies {
        for (suffix, method, body) in [
            ("products", "GET", None),
            ("quote", "POST", Some(quote(vec![line(2, 1)]))),
        ] {
            let error = response(&c, method, &format!("{URI}/{slug}/{suffix}"), body, 502).await;
            assert_eq!(error, json!({"error":"Upstream request failed"}));
        }
    }
    assert_ne!(upstream.requests().len(), 0);
}

#[tokio::test]
async fn batch_position_and_duplicate_identities_are_not_partial_success() {
    let f = fixture().await;
    let (id, slug) = event(&f).await;
    select(&f, id, 2, "12.99").await;
    select(&f, id, 3, "20").await;
    let duplicate = nodes(vec![live(2, 10, "DENY"), live(2, 10, "DENY")]);
    let reordered = nodes(vec![live(3, 10, "DENY"), live(2, 10, "DENY")]);
    let (c, _upstream) = common::client_with_upstream_script(
        vec![duplicate.clone(), duplicate, reordered.clone(), reordered],
        "http",
    )
    .await;
    for _ in 0..2 {
        response(&c, "GET", &format!("{URI}/{slug}/products"), None, 502).await;
        response(
            &c,
            "POST",
            &format!("{URI}/{slug}/quote"),
            Some(quote(vec![line(2, 1), line(3, 1)])),
            502,
        )
        .await;
    }
}

#[tokio::test]
async fn catalogue_payment_capabilities_follow_saved_method_updates() {
    let f = fixture().await;
    let (id, slug) = event(&f).await;
    let c = common::client().await;
    for methods in [
        vec!["stripe"],
        vec!["paypal"],
        vec!["alternative_payment"],
        vec!["stripe", "paypal"],
    ] {
        sqlx::query("UPDATE conventions SET payment_methods = $1 WHERE id = $2")
            .bind(&methods)
            .bind(id)
            .execute(&f.pool())
            .await
            .unwrap();
        let body = get(&c, &format!("{URI}/{slug}/products")).await;
        assert_eq!(body["payment_methods"], json!(methods));
        assert!(body["convention"].get("payment_methods").is_none());
    }
}

#[tokio::test]
async fn adding_22_clickers_to_250_existing_variants_keeps_all_visible_and_quotable() {
    let f = fixture().await;
    let (id, slug) = event(&f).await;
    sqlx::query(
        "INSERT INTO convention_variants (
             convention_id, shopify_product_id, shopify_variant_id, final_price, selection_position
         )
         SELECT $1, 'gid://shopify/Product/1', 'gid://shopify/ProductVariant/' || position,
                12.99, CASE WHEN position < 250 THEN position END
         FROM generate_series(1, 250) AS existing(position)",
    )
    .bind(id)
    .execute(&f.pool())
    .await
    .unwrap();

    let clicker = |number| {
        let mut item = live(number, 5, "DENY");
        item["product"]["id"] = json!("gid://shopify/Product/2");
        item["product"]["title"] = json!("Multifandom Clicker");
        item
    };
    let changes: Vec<_> = (251..=272)
        .map(|number| {
            json!({
                "before": null,
                "after": {
                    "shopify_product_id": "gid://shopify/Product/2",
                    "shopify_variant_id": gid(number),
                    "final_price": "27.50"
                }
            })
        })
        .collect();
    let admin_uri = format!("/api/v1/admin/conventions/{id}/variants");
    let (admin, shopify) = common::client_with_upstream_script(
        (251..=272)
            .chain([251])
            .map(|number| json!({"productVariant":clicker(number)}))
            .collect(),
        "http",
    )
    .await;
    let patch = |changes: Value| {
        common::authed_json(
            "PATCH",
            &admin_uri,
            f.root_id(),
            domain::dto::AdminRole::Admin,
            &json!({"changes":changes}),
        )
    };
    let saved = admin.send(patch(json!(changes))).await.unwrap();
    assert_eq!(saved.status(), 200, "{}", body_json(saved).await);
    let saved = body_json(saved).await;
    assert_eq!(saved["items"].as_array().unwrap().len(), 22);
    assert_eq!(shopify.requests().len(), 22);

    let list_page = |page| {
        common::authed(
            "GET",
            &format!("{admin_uri}?page={page}&per_page=100"),
            f.root_id(),
            domain::dto::AdminRole::Admin,
        )
    };
    let mut selected = Vec::new();
    for page in 1..=3 {
        let loaded = admin.send(list_page(page)).await.unwrap();
        assert_eq!(loaded.status(), 200);
        let loaded = body_json(loaded).await;
        assert_eq!(loaded["has_next"], page < 3);
        selected.extend(loaded["items"].as_array().unwrap().iter().cloned());
    }
    assert_eq!(
        selected
            .iter()
            .map(|row| row["shopify_variant_id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        (1..=272).map(gid).collect::<Vec<_>>(),
    );

    let numbers: Vec<String> = sqlx::query_scalar(
        "SELECT shopify_variant_id FROM convention_variants
         WHERE convention_id = $1
         ORDER BY created_at, id",
    )
    .bind(id)
    .fetch_all(&f.pool())
    .await
    .unwrap();
    let batches: Vec<_> = numbers
        .chunks(50)
        .map(|batch| {
            nodes(
                batch
                    .iter()
                    .map(|gid| {
                        let number: u64 = gid.rsplit('/').next().unwrap().parse().unwrap();
                        if number > 250 {
                            clicker(number)
                        } else {
                            live(number, 5, "DENY")
                        }
                    })
                    .collect(),
            )
        })
        .collect();
    let mut replies = batches.clone();
    replies.push(nodes((251..=272).map(clicker).collect()));
    replies.extend([batches[0].clone(), nodes(Vec::new())]);
    let (customer, upstream) = common::client_with_upstream_script(replies, "http").await;
    let uri = format!("{URI}/{slug}/products");
    let catalogue = get(&customer, &uri).await;
    let clickers = catalogue["products"]
        .as_array()
        .unwrap()
        .iter()
        .find(|product| product["title"] == "Multifandom Clicker")
        .unwrap();
    assert_eq!(clickers["variants"].as_array().unwrap().len(), 22);
    for variant in clickers["variants"].as_array().unwrap() {
        assert_eq!(variant["final_price"], "27.50");
        assert_eq!(variant["max_quantity"], 5);
    }
    let quoted = response(
        &customer,
        "POST",
        &format!("{URI}/{slug}/quote"),
        Some(quote((251..=272).map(|number| line(number, 1)).collect())),
        200,
    )
    .await;
    assert_eq!(quoted["items"].as_array().unwrap().len(), 22);
    assert_eq!(quoted["total"], "605.00");
    assert_eq!(
        response(&customer, "GET", &uri, None, 502).await,
        json!({"error":"Upstream request failed"})
    );
    assert_eq!(
        upstream
            .requests()
            .iter()
            .map(|request| request["variables"]["ids"].as_array().unwrap().len())
            .collect::<Vec<_>>(),
        [50, 50, 50, 50, 50, 22, 22, 50, 50]
    );

    let before = changes[0]["after"].clone();
    let mut after = before.clone();
    after["final_price"] = json!("31.25");
    let edited = admin
        .send(patch(json!([
            {"before":before,"after":after},
            {"before":changes[1]["after"],"after":null},
        ])))
        .await
        .unwrap();
    assert_eq!(edited.status(), 200, "{}", body_json(edited).await);
    let edited = body_json(edited).await;
    assert_eq!(edited["items"][0]["final_price"], "31.25");
    assert_eq!(
        admin
            .send(patch(json!([
                {"before":before,"after":null},
                {"before":changes[2]["after"],"after":null},
            ])))
            .await
            .unwrap()
            .status(),
        409
    );

    let first = body_json(admin.send(list_page(1)).await.unwrap()).await;
    assert_eq!(first["items"], json!(&selected[..100]));
    let last = body_json(admin.send(list_page(3)).await.unwrap()).await;
    assert_eq!(last["items"].as_array().unwrap().len(), 71);
    assert_eq!(last["items"][50]["shopify_variant_id"], gid(251));
    assert_eq!(last["items"][50]["final_price"], "31.25");
    assert_eq!(last["items"][51]["shopify_variant_id"], gid(253));
}
