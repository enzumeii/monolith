use crate::error::AppError;
use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
pub(crate) struct TransferCheckout {
    pub guest_secret_hash: Vec<u8>,
    pub owner_expires_at: DateTime<Utc>,
    pub request_fingerprint: Vec<u8>,
    pub line_fingerprint: Vec<u8>,
    pub draft_number: Option<String>,
}

pub(crate) async fn find(pool: &PgPool, id: Uuid) -> Result<Option<TransferCheckout>, AppError> {
    Ok(sqlx::query_as(
        "SELECT guest_secret_hash, owner_expires_at, request_fingerprint, line_fingerprint, draft_number
         FROM transfer_checkouts
         WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?)
}

pub(crate) async fn claim(
    pool: &PgPool,
    id: Uuid,
    checkout: &TransferCheckout,
) -> Result<bool, AppError> {
    let result = sqlx::query(
        "INSERT INTO transfer_checkouts (
             id, guest_secret_hash, owner_expires_at, request_fingerprint, line_fingerprint
         )
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(id)
    .bind(&checkout.guest_secret_hash)
    .bind(checkout.owner_expires_at)
    .bind(&checkout.request_fingerprint)
    .bind(&checkout.line_fingerprint)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub(crate) async fn save(pool: &PgPool, id: Uuid, draft_number: &str) -> Result<bool, AppError> {
    let result = sqlx::query(
        "UPDATE transfer_checkouts
         SET draft_number = $2
         WHERE id = $1 AND (draft_number IS NULL OR draft_number = $2)",
    )
    .bind(id)
    .bind(draft_number)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub(crate) async fn remove_rejected(pool: &PgPool, id: Uuid) -> Result<(), AppError> {
    sqlx::query(
        "DELETE FROM transfer_checkouts
         WHERE id = $1 AND draft_number IS NULL",
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}
