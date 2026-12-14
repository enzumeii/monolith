use crate::{
    error::AppError,
    models::conventions::{
        Convention, ConventionInput, ConventionVariant, SelectedVariant, method_values,
    },
};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub(crate) async fn list(
    pool: &PgPool,
    page: u32,
    per_page: u32,
    enabled: Option<bool>,
) -> Result<Vec<Convention>, AppError> {
    Ok(sqlx::query_as(
        "SELECT *
         FROM conventions
         WHERE ($1::bool IS NULL OR preorder_enabled = $1)
         ORDER BY created_at DESC, id DESC
         LIMIT $2 OFFSET $3",
    )
    .bind(enabled)
    .bind(i64::from(per_page) + 1)
    .bind(i64::from(page - 1) * i64::from(per_page))
    .fetch_all(pool)
    .await?)
}

pub(crate) async fn find(pool: &PgPool, id: Uuid) -> Result<Option<Convention>, AppError> {
    Ok(sqlx::query_as(
        "SELECT *
         FROM conventions
         WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?)
}

pub(crate) async fn insert(pool: &PgPool, v: &ConventionInput) -> Result<Convention, AppError> {
    sqlx::query_as(
        "INSERT INTO conventions (
             slug, name, logo_url, country_code, event_starts_on, event_ends_on,
             description_markdown, currency_code, payment_methods
         )
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         RETURNING *",
    )
    .bind(&v.slug)
    .bind(&v.name)
    .bind(&v.logo_url)
    .bind(&v.country_code)
    .bind(v.event_starts_on)
    .bind(v.event_ends_on)
    .bind(&v.description_markdown)
    .bind(&v.currency_code)
    .bind(method_values(&v.payment_methods))
    .fetch_one(pool)
    .await
    .map_err(conflict)
}

pub(crate) async fn lock(c: &mut PgConnection, id: Uuid) -> Result<Option<Convention>, AppError> {
    Ok(sqlx::query_as(
        "SELECT *
         FROM conventions
         WHERE id = $1
         FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(c)
    .await?)
}

pub(crate) async fn update(
    c: &mut PgConnection,
    id: Uuid,
    v: &ConventionInput,
) -> Result<Convention, AppError> {
    Ok(sqlx::query_as(
        "UPDATE conventions
         SET name = $2,
             logo_url = $3,
             country_code = $4,
             event_starts_on = $5,
             event_ends_on = $6,
             description_markdown = $7,
             payment_methods = $8,
             preorder_enabled = $9,
             updated_at = GREATEST(CURRENT_TIMESTAMP, updated_at + INTERVAL '1 microsecond')
         WHERE id = $1
         RETURNING *",
    )
    .bind(id)
    .bind(&v.name)
    .bind(&v.logo_url)
    .bind(&v.country_code)
    .bind(v.event_starts_on)
    .bind(v.event_ends_on)
    .bind(&v.description_markdown)
    .bind(method_values(&v.payment_methods))
    .bind(v.preorder_enabled)
    .fetch_one(c)
    .await?)
}

pub(crate) async fn delete(c: &mut PgConnection, id: Uuid) -> Result<(), AppError> {
    sqlx::query(
        "DELETE FROM conventions
         WHERE id = $1",
    )
    .bind(id)
    .execute(c)
    .await?;
    Ok(())
}

pub(crate) async fn variants<'e, E>(c: E, id: Uuid) -> Result<Vec<ConventionVariant>, AppError>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    variants_in_order(c, id, false, None, 0, None).await
}

pub(crate) async fn backoffice_variants<'e, E>(
    c: E,
    id: Uuid,
) -> Result<Vec<ConventionVariant>, AppError>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    variants_in_order(c, id, true, None, 0, None).await
}

pub(crate) async fn variant_page(
    pool: &PgPool,
    id: Uuid,
    page: u32,
    per_page: u32,
) -> Result<Vec<ConventionVariant>, AppError> {
    variants_in_order(
        pool,
        id,
        true,
        Some(i64::from(per_page) + 1),
        i64::from(page - 1) * i64::from(per_page),
        None,
    )
    .await
}

pub(crate) async fn variant_subset<'e, E>(
    c: E,
    id: Uuid,
    ids: &[&str],
) -> Result<Vec<ConventionVariant>, AppError>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    variants_in_order(c, id, true, None, 0, Some(ids)).await
}

pub(crate) async fn replace(
    c: &mut PgConnection,
    id: Uuid,
    items: &[SelectedVariant],
) -> Result<Vec<ConventionVariant>, AppError> {
    let ids: Vec<_> = items
        .iter()
        .map(|v| v.input.shopify_variant_id.as_str())
        .collect();
    sqlx::query(
        "DELETE FROM convention_variants
         WHERE convention_id = $1
           AND NOT (shopify_variant_id = ANY($2))",
    )
    .bind(id)
    .bind(ids)
    .execute(&mut *c)
    .await?;
    for (position, selected) in (1..).zip(items) {
        upsert(c, id, selected, Some(position)).await?;
    }
    backoffice_variants(c, id).await
}

pub(crate) async fn apply_variant_changes(
    c: &mut PgConnection,
    id: Uuid,
    removals: &[&str],
    writes: &[(bool, SelectedVariant)],
) -> Result<Vec<ConventionVariant>, AppError> {
    if !removals.is_empty() {
        sqlx::query(
            "DELETE FROM convention_variants
             WHERE convention_id = $1
               AND shopify_variant_id = ANY($2)",
        )
        .bind(id)
        .bind(removals)
        .execute(&mut *c)
        .await?;
    }
    let mut last_position: i32 = if writes.iter().any(|(is_new, _)| *is_new) {
        sqlx::query_scalar(
            "WITH ranked AS (
                 SELECT id,
                        MAX(selection_position) OVER () AS last_position,
                        ROW_NUMBER() OVER (PARTITION BY selection_position IS NULL ORDER BY created_at, id) AS rank
                 FROM convention_variants
                 WHERE convention_id = $1
             ), positioned AS (
                 UPDATE convention_variants AS variant
                 SET selection_position = COALESCE(ranked.last_position, 0) + ranked.rank
                 FROM ranked
                 WHERE variant.id = ranked.id
                   AND variant.selection_position IS NULL
                 RETURNING variant.selection_position
             )
             SELECT GREATEST(
                 COALESCE((SELECT MAX(selection_position) FROM positioned), 0),
                 COALESCE((SELECT MAX(last_position) FROM ranked), 0)
             )",
        )
        .bind(id)
        .fetch_one(&mut *c)
        .await?
    } else {
        0
    };
    for (is_new, selected) in writes {
        let position = if *is_new {
            last_position = last_position.checked_add(1).ok_or_else(|| {
                AppError::new(
                    axum::http::StatusCode::CONFLICT,
                    "Convention selection order is exhausted",
                )
            })?;
            Some(last_position)
        } else {
            None
        };
        upsert(c, id, selected, position).await?;
    }
    let written_ids: Vec<_> = writes
        .iter()
        .map(|(_, row)| row.input.shopify_variant_id.as_str())
        .collect();
    variant_subset(c, id, &written_ids).await
}

pub(crate) async fn has_variants(c: &mut PgConnection, id: Uuid) -> Result<bool, AppError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1
             FROM convention_variants
             WHERE convention_id = $1
         )",
    )
    .bind(id)
    .fetch_one(c)
    .await?)
}

pub(crate) async fn public_directory(
    pool: &PgPool,
    today: chrono::NaiveDate,
    country: Option<&str>,
    page: u32,
    per_page: u32,
) -> Result<Vec<Convention>, AppError> {
    Ok(sqlx::query_as(
        "SELECT *
         FROM conventions
         WHERE preorder_enabled = TRUE
           AND event_ends_on >= $1
         ORDER BY CASE WHEN country_code = $2 THEN 0 ELSE 1 END,
                  event_starts_on, slug, id
         LIMIT $3 OFFSET $4",
    )
    .bind(today)
    .bind(country)
    .bind(i64::from(per_page) + 1)
    .bind(i64::from(page - 1) * i64::from(per_page))
    .fetch_all(pool)
    .await?)
}

pub(crate) async fn public_find(pool: &PgPool, slug: &str) -> Result<Option<Convention>, AppError> {
    Ok(sqlx::query_as(
        "SELECT *
         FROM conventions
         WHERE slug = $1
           AND preorder_enabled = TRUE",
    )
    .bind(slug)
    .fetch_optional(pool)
    .await?)
}

fn conflict(error: sqlx::Error) -> AppError {
    if let sqlx::Error::Database(ref db) = error
        && db.is_unique_violation()
        && db.constraint() == Some("conventions_slug_key")
    {
        return AppError::new(
            axum::http::StatusCode::CONFLICT,
            "Convention slug already exists",
        )
        .with_source(error);
    }
    error.into()
}

async fn upsert(
    c: &mut PgConnection,
    id: Uuid,
    selected: &SelectedVariant,
    position: Option<i32>,
) -> Result<(), AppError> {
    let item = &selected.input;
    let display = &selected.display;
    sqlx::query(
        "INSERT INTO convention_variants (
             convention_id, shopify_product_id, shopify_variant_id, final_price,
             product_title, variant_title, sku, product_image_url, variant_image_url,
             inventory_policy, selection_position
         )
         VALUES ($1, $2, $3, $4::text::numeric, $5, $6, $7, $8, $9, $10, $11)
         ON CONFLICT (convention_id, shopify_variant_id) DO UPDATE
         SET shopify_product_id = EXCLUDED.shopify_product_id,
             final_price = EXCLUDED.final_price,
             product_title = EXCLUDED.product_title,
             variant_title = EXCLUDED.variant_title,
             sku = EXCLUDED.sku,
             product_image_url = EXCLUDED.product_image_url,
             variant_image_url = EXCLUDED.variant_image_url,
             inventory_policy = EXCLUDED.inventory_policy,
             selection_position = COALESCE(EXCLUDED.selection_position, convention_variants.selection_position),
             updated_at = CASE
                 WHEN convention_variants.final_price IS DISTINCT FROM EXCLUDED.final_price
                   OR convention_variants.shopify_product_id IS DISTINCT FROM EXCLUDED.shopify_product_id
                   OR (convention_variants.product_title, convention_variants.variant_title,
                       convention_variants.sku, convention_variants.product_image_url,
                       convention_variants.variant_image_url, convention_variants.inventory_policy)
                      IS DISTINCT FROM
                      (EXCLUDED.product_title, EXCLUDED.variant_title, EXCLUDED.sku,
                       EXCLUDED.product_image_url, EXCLUDED.variant_image_url, EXCLUDED.inventory_policy)
                 THEN GREATEST(CURRENT_TIMESTAMP, convention_variants.updated_at + INTERVAL '1 microsecond')
                 ELSE convention_variants.updated_at
             END",
    )
    .bind(id)
    .bind(&item.shopify_product_id)
    .bind(&item.shopify_variant_id)
    .bind(&item.final_price)
    .bind(&display.product_title)
    .bind(&display.variant_title)
    .bind(&display.sku)
    .bind(display.product_image.as_ref().map(|image| &image.url))
    .bind(display.variant_image.as_ref().map(|image| &image.url))
    .bind(display.inventory_policy.map(|policy| match policy {
        domain::dto::CatalogueInventoryPolicy::Deny => "DENY",
        domain::dto::CatalogueInventoryPolicy::Continue => "CONTINUE",
    }))
    .bind(position)
    .execute(&mut *c)
    .await?;
    Ok(())
}

async fn variants_in_order<'e, E>(
    c: E,
    id: Uuid,
    selection_order: bool,
    limit: Option<i64>,
    offset: i64,
    ids: Option<&[&str]>,
) -> Result<Vec<ConventionVariant>, AppError>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    Ok(sqlx::query_as(
        "SELECT id, convention_id, shopify_product_id, shopify_variant_id,
                final_price::text, product_title, variant_title, sku,
                product_image_url, variant_image_url, inventory_policy,
                created_at, updated_at
         FROM convention_variants
         WHERE convention_id = $1
           AND ($5::text[] IS NULL OR shopify_variant_id = ANY($5))
         ORDER BY CASE WHEN $2 THEN selection_position END NULLS LAST, created_at, id
         LIMIT $3 OFFSET $4",
    )
    .bind(id)
    .bind(selection_order)
    .bind(limit)
    .bind(offset)
    .bind(ids)
    .fetch_all(c)
    .await?)
}
