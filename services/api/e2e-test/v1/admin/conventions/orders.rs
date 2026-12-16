use super::{URI, create, input};
use crate::common::{
    JWT_SECRET, ProviderConfig, TestClient, TestFixture, assert_report_auth, assert_report_error,
    assert_report_unavailable, authed, body_json, client, client_with_providers,
    client_with_unreachable_shopify, client_with_upstream_script, fixture, scripted_upstream,
};
use axum::{body::Body, http::Request, response::Response};
use domain::dto::AdminRole;
use serde_json::{Value, json};
use uuid::Uuid;

const CONVENTION_CREATED: &str = "2026-10-01T00:00:00Z";
const CHECKOUT_CREATED: &str = "2026-10-10T12:01:00Z";
const TRANSFER_QUERY: &str = "ConventionTransferDrafts";
const NODES_QUERY: &str = "ConventionOrderNodes";

#[tokio::test]
async fn convention_orders_merge_and_page_existing_stripe_paypal_and_transfer_rows() {
    let f = fixture().await;
    let c = client().await;
    let slug = f.prefix();
    let id = convention(&c, &f, slug).await;
    let other_slug = format!("{slug}-other");
    let other = convention(&c, &f, &other_slug).await;
    let path = orders_path(id);
    let stripe = Uuid::new_v4();
    let paypal = Uuid::from_u128(stripe.as_u128() - 1);
    let session = format!("cs_test_{stripe}");
    insert_checkout(&f, id, CheckoutRow::stripe_completed(stripe, &session)).await;
    insert_checkout(&f, id, CheckoutRow::paypal(paypal)).await;
    insert_checkout(&f, other, CheckoutRow::paypal(Uuid::new_v4())).await;

    let mut unrelated = transfer(30, &other_slug, "2026-10-10T12:03:00Z");
    unrelated["email"] = json!("other-convention@example.test");
    let open = transfer(20, slug, "2026-10-10T12:02:00Z");
    let mut converted = transfer(10, slug, "2026-10-10T12:00:00Z");
    converted["status"] = json!("COMPLETED");
    converted["order"] = linked_order(101, "PAID");
    let (configured, upstream) = client_with_upstream_script(
        vec![
            drafts(&[
                ("foreign", unrelated),
                ("open", open),
                ("converted", converted.clone()),
            ]),
            json!({"nodes":[paid_stripe_order(id, slug, stripe, &session)]}),
            drafts(&[("converted", converted)]),
        ],
        "http",
    )
    .await;

    let first = get_ok(&configured, &f, &format!("{path}?per_page=2")).await;
    assert_eq!(first["convention_name"], "Convention");
    assert_eq!(first["items"].as_array().unwrap().len(), 2);
    assert_open_transfer(&first["items"][0], 20);
    assert_eq!(
        first["items"][1],
        json!({
            "id":stripe,
            "customer_email":"stripe@example.test",
            "payment_amount":"10.99",
            "payment_currency":"AUD",
            "shopify":{"kind":"order","id":"gid://shopify/Order/102","name":"#102"},
            "payment_method":"stripe",
            "payment_reference":{"kind":"stripe_payment_intent","value":"pi_fixture"},
            "status":"completed"
        })
    );
    let cursor = first["next_cursor"].as_str().unwrap();
    let wrong_convention = read(
        &configured,
        &f,
        &format!("{}?per_page=2&cursor={cursor}", orders_path(other)),
    )
    .await;
    assert_eq!(wrong_convention.status(), 400);
    let second = get_ok(
        &configured,
        &f,
        &format!("{path}?per_page=2&cursor={cursor}"),
    )
    .await;
    assert_eq!(second["next_cursor"], Value::Null);
    assert_eq!(second["items"].as_array().unwrap().len(), 2);
    assert_eq!(
        second["items"][0],
        json!({
            "id":paypal,
            "customer_email":"paypal@example.test",
            "payment_amount":"12.00",
            "payment_currency":"AUD",
            "shopify":null,
            "payment_method":"paypal",
            "payment_reference":null,
            "status":"requires_action"
        })
    );
    assert_eq!(
        second["items"][1],
        json!({
            "id":"gid://shopify/DraftOrder/10",
            "customer_email":"transfer-10@example.test",
            "payment_amount":"90.50",
            "payment_currency":"AUD",
            "shopify":{"kind":"order","id":"gid://shopify/Order/101","name":"#101"},
            "payment_method":"alternative_payment",
            "payment_reference":{"kind":"shopify_draft_number","value":"#D10"},
            "status":"paid"
        })
    );
    let requests = upstream.requests();
    assert_eq!(requests.len(), 3);
    assert_qr_search(&requests[0], slug, 3, None);
    assert_eq!(requests[1]["operationName"], NODES_QUERY);
    assert_eq!(
        requests[1]["variables"]["ids"],
        json!(["gid://shopify/Order/102"])
    );
    assert_qr_search(&requests[2], slug, 3, Some("open"));
    assert_checkout_count(&f, id, 2).await;
}

#[tokio::test]
async fn convention_orders_keep_transfer_identity_when_the_draft_converts() {
    let f = fixture().await;
    let c = client().await;
    let slug = f.prefix();
    let id = convention(&c, &f, slug).await;
    let path = orders_path(id);
    let open = transfer(10, slug, "2026-10-10T12:00:00Z");
    let mut converted = open.clone();
    converted["status"] = json!("COMPLETED");
    converted["order"] = linked_order(101, "REFUNDED");
    let (configured, upstream) = client_with_upstream_script(
        vec![drafts(&[("draft", open)]), drafts(&[("draft", converted)])],
        "http",
    )
    .await;

    let before = get_ok(&configured, &f, &path).await;
    assert_eq!(before["items"].as_array().unwrap().len(), 1);
    assert_open_transfer(&before["items"][0], 10);
    let after = get_ok(&configured, &f, &path).await;
    assert_eq!(after["items"].as_array().unwrap().len(), 1);
    assert_eq!(after["items"][0]["id"], before["items"][0]["id"]);
    assert_eq!(
        after["items"][0]["payment_reference"],
        before["items"][0]["payment_reference"]
    );
    assert_eq!(after["items"][0]["shopify"]["kind"], "order");
    assert_eq!(after["items"][0]["shopify"]["name"], "#101");
    assert_eq!(after["items"][0]["status"], "refunded");
    for request in upstream.requests() {
        assert_qr_search(&request, slug, 26, None);
    }
}

#[tokio::test]
async fn convention_orders_keep_historical_local_rows_without_shopify_enrichment() {
    let f = fixture().await;
    let c = client().await;
    let id = convention(&c, &f, f.prefix()).await;
    let checkout = Uuid::new_v4();
    let resource = format!("PAYPAL-{checkout}");
    let legacy = CheckoutRow {
        email: None,
        resource: Some(&resource),
        order: Some("gid://shopify/Order/103"),
        payment_state: "paid",
        completion_state: "completed",
        payment_amount: None,
        ..CheckoutRow::paypal(checkout)
    };
    insert_checkout(&f, id, legacy).await;
    let (configured, upstream) =
        client_with_upstream_script(vec![drafts(&[]), json!({"nodes":[null]})], "http").await;
    let body = get_ok(&configured, &f, &orders_path(id)).await;
    assert_eq!(
        body["items"],
        json!([{
            "id":checkout,
            "customer_email":null,
            "payment_amount":null,
            "payment_currency":null,
            "shopify":{"kind":"order","id":"gid://shopify/Order/103","name":null},
            "payment_method":"paypal",
            "payment_reference":{"kind":"paypal_order","value":resource},
            "status":"completed"
        }])
    );
    assert_eq!(body["next_cursor"], Value::Null);
    let requests = upstream.requests();
    assert_eq!(requests.len(), 2);
    assert_qr_search(&requests[0], f.prefix(), 26, None);
    assert_eq!(requests[1]["operationName"], NODES_QUERY);
    assert_eq!(
        requests[1]["variables"],
        json!({"ids":["gid://shopify/Order/103"]})
    );
}

#[tokio::test]
async fn convention_orders_skip_drafts_without_exact_existing_transfer_identity() {
    let f = fixture().await;
    let c = client().await;
    let slug = f.prefix();
    let id = convention(&c, &f, slug).await;
    let other_slug = format!("{slug}-other");
    let other_id = convention(&c, &f, &other_slug).await;
    let mut no_marker = transfer(10, slug, "2026-10-10T12:00:00Z");
    no_marker["tags"] = json!([slug, "alternative-payment", "qr-not-a-digest"]);
    let mut wrong_method = transfer(11, slug, "2026-10-10T11:00:00Z");
    wrong_method["tags"] = json!([slug, qr_marker(11)]);
    let mut ambiguous = transfer(12, slug, "2026-10-10T10:00:00Z");
    ambiguous["tags"] = json!([slug, "alternative-payment", qr_marker(12), qr_marker(13)]);
    let mut conflicting = transfer(15, slug, "2026-10-10T09:00:00Z");
    conflicting["tags"] = json!([slug, other_slug, "alternative-payment", qr_marker(15)]);
    let stale = transfer(14, slug, "2026-09-10T11:00:00Z");
    let valid = transfer(13, slug, "2026-10-09T11:00:00Z");
    let mut first_page = drafts(&[
        ("wrong-marker", no_marker),
        ("wrong-method", wrong_method),
        ("ambiguous", ambiguous),
        ("conflicting", conflicting.clone()),
    ]);
    first_page["draftOrders"]["pageInfo"]["hasNextPage"] = json!(true);
    let (configured, upstream) = client_with_upstream_script(
        vec![
            first_page,
            drafts(&[("valid", valid), ("stale", stale)]),
            drafts(&[("conflicting", conflicting)]),
        ],
        "http",
    )
    .await;
    let path = orders_path(id);
    let body = get_ok(&configured, &f, &path).await;
    assert_eq!(body["items"], json!([]));
    let cursor = body["next_cursor"].as_str().unwrap();
    let body = get_ok(&configured, &f, &format!("{path}?cursor={cursor}")).await;
    assert_eq!(body["next_cursor"], Value::Null);
    assert_eq!(body["items"].as_array().unwrap().len(), 1);
    assert_open_transfer(&body["items"][0], 13);
    let other = get_ok(&configured, &f, &orders_path(other_id)).await;
    assert_eq!(other["items"], json!([]));
    assert_eq!(other["next_cursor"], Value::Null);
    let requests = upstream.requests();
    assert_eq!(requests.len(), 3);
    assert_qr_search(&requests[0], slug, 26, None);
    assert_qr_search(&requests[1], slug, 26, Some("conflicting"));
    assert_qr_search(&requests[2], &other_slug, 26, None);
}

#[tokio::test]
async fn convention_orders_do_not_attribute_a_shared_truncated_tag() {
    let f = fixture().await;
    let c = client().await;
    let shared_tag = format!("{}-{}", f.prefix(), "x".repeat(27));
    let first = convention(&c, &f, &format!("{shared_tag}-first")).await;
    let second = convention(&c, &f, &format!("{shared_tag}-second")).await;
    let truncated = transfer(9, &shared_tag, "2026-10-10T12:00:00Z");
    let (configured, _upstream) = client_with_upstream_script(
        vec![
            drafts(&[("truncated", truncated.clone())]),
            drafts(&[("truncated", truncated)]),
        ],
        "http",
    )
    .await;
    for id in [first, second] {
        let body = get_ok(&configured, &f, &orders_path(id)).await;
        assert_eq!(body["items"], json!([]));
        assert_eq!(body["next_cursor"], Value::Null);
    }
}

#[tokio::test]
async fn convention_orders_validate_requests_and_preserve_authentication() {
    let f = fixture().await;
    let c = client().await;
    let id = convention(&c, &f, f.prefix()).await;
    let path = orders_path(id);
    let (configured, upstream) =
        client_with_upstream_script(vec![drafts(&[]), drafts(&[]), drafts(&[])], "http").await;
    assert_report_auth(&configured, &path).await;
    let expired = jsonwebtoken::encode(
        &jsonwebtoken::Header::default(),
        &json!({"sub":f.root_id(),"username":"fixture","role":"ADMIN","exp":1}),
        &jsonwebtoken::EncodingKey::from_secret(&hex::decode(JWT_SECRET).unwrap()),
    )
    .unwrap();
    let response = configured
        .send(
            Request::builder()
                .uri(&path)
                .header("authorization", format!("Bearer {expired}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_report_error(response, 401, "Invalid or expired token").await;
    assert_eq!(
        read(&configured, &f, &format!("{URI}/bad-id/orders"))
            .await
            .status(),
        400
    );
    for suffix in [
        "per_page=0",
        "per_page=101",
        "per_page=-1",
        "per_page=bad",
        "per_page=1&per_page=2",
        "unknown=1",
        "cursor=",
        "cursor=%20",
        "cursor=not-a-cursor",
        "cursor=first&cursor=second",
        &format!("cursor={}", "A".repeat(8_200)),
    ] {
        let response = read(&configured, &f, &format!("{path}?{suffix}")).await;
        assert_eq!(response.status(), 400, "{suffix}");
        assert!(body_json(response).await["error"].is_string());
    }
    assert_eq!(
        read(&configured, &f, &orders_path(Uuid::new_v4()))
            .await
            .status(),
        404
    );
    let mut invalid_session = authed("GET", &path, f.root_id(), AdminRole::Admin);
    invalid_session
        .headers_mut()
        .insert("x-session-mode", "invalid".parse().unwrap());
    assert_report_error(
        configured.send(invalid_session).await.unwrap(),
        400,
        "Invalid session mode",
    )
    .await;
    assert_eq!(upstream.requests(), [] as [Value; 0]);

    let login = crate::v1::auth::cookie_login(&f.username("root"), "fixture-root-password").await;
    assert_eq!(login.status(), 200);
    let cookie = crate::v1::auth::cookie_pair(&login);
    let response = configured
        .send(
            Request::builder()
                .uri(format!("{path}?per_page=1"))
                .header("x-session-mode", "cookie")
                .header("cookie", &cookie)
                .header("origin", "http://127.0.0.1:8084")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        response.headers()["access-control-allow-origin"],
        "http://127.0.0.1:8084"
    );
    assert_eq!(
        response.headers()["access-control-allow-credentials"],
        "true"
    );
    assert_empty(response).await;
    let response = configured
        .send(
            Request::builder()
                .uri(&path)
                .header("x-session-mode", "cookie")
                .header("cookie", &cookie)
                .header("origin", "https://disallowed.example.test")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        !response
            .headers()
            .contains_key("access-control-allow-origin")
    );
    assert_empty(response).await;
    let response = configured
        .send(authed(
            "GET",
            &format!("{path}?per_page=100"),
            f.root_id(),
            AdminRole::SuperAdmin,
        ))
        .await
        .unwrap();
    assert_empty(response).await;
    let requests = upstream.requests();
    assert_eq!(requests.len(), 3);
    assert_qr_search(&requests[0], f.prefix(), 2, None);
    assert_qr_search(&requests[1], f.prefix(), 26, None);
    assert_qr_search(&requests[2], f.prefix(), 101, None);
}

#[tokio::test]
async fn convention_orders_return_safe_shopify_errors_without_partial_results() {
    let f = fixture().await;
    let c = client().await;
    let id = convention(&c, &f, f.prefix()).await;
    let path = orders_path(id);
    let stripe = Uuid::new_v4();
    let session = format!("cs_test_{stripe}");
    insert_checkout(&f, id, CheckoutRow::stripe_completed(stripe, &session)).await;
    assert_report_unavailable(&c, &path, f.root_id(), AdminRole::Admin).await;
    let refused = client_with_unreachable_shopify().await;
    assert_report_error(
        read(&refused, &f, &path).await,
        502,
        "Upstream request failed",
    )
    .await;
    for (prefix, op) in [(vec![], TRANSFER_QUERY), (vec![drafts(&[])], NODES_QUERY)] {
        for failure in [
            "http",
            "graphql",
            "partial",
            "malformed",
            "missing",
            "shape",
            "timeout",
        ] {
            let expected_count = prefix.len() + 1;
            let (configured, upstream) = client_with_upstream_script(prefix.clone(), failure).await;
            let response = read(&configured, &f, &path).await;
            assert_report_error(
                response,
                if failure == "timeout" { 504 } else { 502 },
                "Upstream request failed",
            )
            .await;
            let requests = upstream.requests();
            assert_eq!(requests.len(), expected_count, "{op}, {failure}");
            assert_eq!(requests.last().unwrap()["operationName"], op);
        }
    }
    assert_checkout_count(&f, id, 1).await;
}

#[tokio::test]
async fn convention_orders_return_safe_database_read_errors() {
    let f = fixture().await;
    let c = client().await;
    let id = convention(&c, &f, f.prefix()).await;
    let path = orders_path(id);
    let role = format!("{}_database", f.prefix());
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE ROLE {role} LOGIN PASSWORD 'e2e-convention-orders';
         GRANT USAGE ON SCHEMA public TO {role};
         GRANT SELECT ON ALL TABLES IN SCHEMA public TO {role};"
    )))
    .execute(&f.pool())
    .await
    .unwrap();
    let mut url = reqwest::Url::parse(&crate::common::database_url()).unwrap();
    url.set_username(&role).unwrap();
    url.set_password(Some("e2e-convention-orders")).unwrap();
    let (shopify, upstream) = scripted_upstream(vec![], "http").await;
    let restricted = client_with_providers(ProviderConfig {
        database_url: Some(url.as_str()),
        scheduler_enabled: Some(false),
        shopify_url: Some(&shopify),
        ..Default::default()
    })
    .await;
    for table in ["conventions", "checkouts"] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "REVOKE SELECT ON {table} FROM {role};"
        )))
        .execute(&f.pool())
        .await
        .unwrap();
        assert_report_error(
            read(&restricted, &f, &path).await,
            500,
            "Internal server error",
        )
        .await;
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "GRANT SELECT ON {table} TO {role};"
        )))
        .execute(&f.pool())
        .await
        .unwrap();
    }
    assert_eq!(upstream.requests(), [] as [Value; 0]);
}

struct CheckoutRow<'a> {
    id: Uuid,
    provider: &'a str,
    email: Option<&'a str>,
    resource: Option<&'a str>,
    order: Option<&'a str>,
    payment_state: &'a str,
    completion_state: &'a str,
    payment_amount: Option<i64>,
    shopify_amount: Option<i64>,
}

impl<'a> CheckoutRow<'a> {
    fn paypal(id: Uuid) -> Self {
        Self {
            id,
            provider: "paypal",
            email: Some("paypal@example.test"),
            resource: None,
            order: None,
            payment_state: "requires_action",
            completion_state: "not_started",
            payment_amount: Some(1_200),
            shopify_amount: None,
        }
    }
    fn stripe_completed(id: Uuid, resource: &'a str) -> Self {
        Self {
            id,
            provider: "stripe",
            email: None,
            resource: Some(resource),
            order: Some("gid://shopify/Order/102"),
            payment_state: "paid",
            completion_state: "completed",
            payment_amount: Some(1_099),
            shopify_amount: Some(15_000),
        }
    }
}

async fn convention(c: &TestClient, f: &TestFixture, slug: &str) -> Uuid {
    let mut request = input(slug);
    request["currency_code"] = json!("AUD");
    request["payment_methods"] = json!(["stripe", "paypal", "alternative_payment"]);
    let created = create(c, f, request).await;
    assert_eq!(created["preorder_enabled"], false);
    let id = Uuid::parse_str(created["id"].as_str().unwrap()).unwrap();
    sqlx::query(
        "UPDATE conventions
         SET created_at = $2::TEXT::TIMESTAMPTZ
         WHERE id = $1",
    )
    .bind(id)
    .bind(CONVENTION_CREATED)
    .execute(&f.pool())
    .await
    .unwrap();
    id
}

async fn insert_checkout(f: &TestFixture, convention_id: Uuid, row: CheckoutRow<'_>) {
    sqlx::query(
        "INSERT INTO checkouts (
             id, guest_secret_hash, owner_expires_at, request_fingerprint,
             convention_id, convention_slug, provider, provider_account_id, provider_environment,
             evidence_hash, required_tag_hashes, correlation_version, customer_email,
             provider_resource_id, order_id, payment_state, completion_state, created_at,
             payment_amount_minor, payment_currency, shopify_amount_minor, shopify_currency
         )
         SELECT $1, decode(repeat('00', 32), 'hex'), CURRENT_TIMESTAMP, decode(repeat('01', 32), 'hex'),
                id, slug, $3, 'test-account', 'test',
                decode(repeat('02', 32), 'hex'), ARRAY[]::BYTEA[],
                CASE WHEN $10::BIGINT IS NULL THEN 1 ELSE 3 END, $4,
                $5, $6, $7, $8, $9::TEXT::TIMESTAMPTZ,
                $10, CASE WHEN $10 IS NOT NULL THEN 'AUD' END,
                $11::BIGINT, CASE WHEN $11 IS NOT NULL THEN 'USD' END
         FROM conventions
         WHERE id = $2",
    )
    .bind(row.id)
    .bind(convention_id)
    .bind(row.provider)
    .bind(row.email)
    .bind(row.resource)
    .bind(row.order)
    .bind(row.payment_state)
    .bind(row.completion_state)
    .bind(CHECKOUT_CREATED)
    .bind(row.payment_amount)
    .bind(row.shopify_amount)
    .execute(&f.pool())
    .await
    .unwrap();
}

fn orders_path(id: Uuid) -> String {
    format!("{URI}/{id}/orders")
}

async fn read(c: &TestClient, f: &TestFixture, path: &str) -> Response {
    c.send(authed("GET", path, f.root_id(), AdminRole::Admin))
        .await
        .unwrap()
}

async fn get_ok(c: &TestClient, f: &TestFixture, path: &str) -> Value {
    let response = read(c, f, path).await;
    let status = response.status();
    assert_no_store(&response);
    let body = body_json(response).await;
    assert_eq!(status, 200, "{body}");
    body
}

async fn assert_empty(response: Response) {
    assert_eq!(response.status(), 200);
    assert_no_store(&response);
    assert_eq!(
        body_json(response).await,
        json!({"convention_name":"Convention","items":[],"next_cursor":null})
    );
}

fn assert_no_store(response: &Response) {
    let cache_control = response.headers()["cache-control"].to_str().unwrap();
    assert!(
        cache_control
            .split(',')
            .any(|part| part.trim() == "no-store")
    );
}

async fn assert_checkout_count(f: &TestFixture, id: Uuid, expected: i64) {
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*)
         FROM checkouts
         WHERE convention_id = $1",
    )
    .bind(id)
    .fetch_one(&f.pool())
    .await
    .unwrap();
    assert_eq!(count, expected);
}

fn qr_marker(n: u64) -> String {
    format!("qr-{n:032x}")
}

fn transfer(n: u64, slug: &str, created_at: &str) -> Value {
    json!({
        "id": format!("gid://shopify/DraftOrder/{n}"),
        "name": format!("#D{n}"),
        "createdAt": created_at,
        "status": "OPEN",
        "tags": [slug, "alternative-payment", qr_marker(n)],
        "email": format!("transfer-{n}@example.test"),
        "note2": "Amount to pay by QR/bank transfer: AUD 90.50\n\nCustomer note:\nSynthetic private note",
        "order": null
    })
}

fn linked_order(n: u64, status: &str) -> Value {
    json!({
        "id": format!("gid://shopify/Order/{n}"),
        "name": format!("#{n}"),
        "displayFinancialStatus": status,
        "cancelledAt": null
    })
}

fn paid_stripe_order(convention_id: Uuid, slug: &str, checkout: Uuid, session: &str) -> Value {
    let checkout = checkout.to_string();
    let convention_id = convention_id.to_string();
    let mut order = linked_order(102, "PAID");
    order["__typename"] = json!("Order");
    order["email"] = json!("stripe@example.test");
    order["customAttributes"] = Value::Array(
        [
            ("checkout_id", checkout.as_str()),
            ("convention_id", convention_id.as_str()),
            ("convention_slug", slug),
            ("payment_provider", "stripe"),
            ("checkout_correlation_version", "3"),
            ("stripe_checkout_session_id", session),
            ("stripe_payment_intent_id", "pi_fixture"),
            ("stripe_charge_id", "ch_fixture"),
            ("payment_amount_minor", "1099"),
            ("payment_currency", "AUD"),
            ("shopify_amount_minor", "15000"),
            ("shopify_currency", "USD"),
        ]
        .into_iter()
        .map(|(key, value)| json!({"key":key,"value":value}))
        .collect(),
    );
    order
}

fn drafts(edges: &[(&str, Value)]) -> Value {
    let end_cursor = edges.last().map(|(cursor, _)| cursor);
    let edges: Vec<_> = edges
        .iter()
        .map(|(cursor, node)| json!({"cursor":cursor,"node":node}))
        .collect();
    json!({"draftOrders":{"edges":edges,"pageInfo":{"hasNextPage":false,"endCursor":end_cursor}}})
}

fn assert_qr_search(request: &Value, slug: &str, first: u32, after: Option<&str>) {
    assert_eq!(request["operationName"], TRANSFER_QUERY);
    assert_eq!(
        request["variables"],
        json!({"first":first,"after":after,"search":format!("tag:'{slug}' AND tag:'alternative-payment'")})
    );
    assert!(!request["query"].as_str().unwrap().contains("mutation"));
}

fn assert_open_transfer(row: &Value, n: u64) {
    assert_eq!(
        row,
        &json!({
            "id":format!("gid://shopify/DraftOrder/{n}"),
            "customer_email":format!("transfer-{n}@example.test"),
            "payment_amount":"90.50",
            "payment_currency":"AUD",
            "shopify":{
                "kind":"draft_order",
                "id":format!("gid://shopify/DraftOrder/{n}"),
                "name":format!("#D{n}")
            },
            "payment_method":"alternative_payment",
            "payment_reference":{"kind":"shopify_draft_number","value":format!("#D{n}")},
            "status":"awaiting_transfer"
        })
    );
}
