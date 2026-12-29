// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Amendments
// SPDX-License-Identifier: Apache-2.0

//! Lend8:Amendments HTTP handlers - deal amendment records (`DESIGN.md` §4).

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::config::AmendmentsConfig;
use crate::policy::Engine;

/// Shared application state bound into the shell.
#[derive(Clone)]
pub struct AppState {
    /// Amendments configuration.
    pub config: Arc<AmendmentsConfig>,
    /// Capped PostgreSQL pool.
    pub pool: sqlx::PgPool,
    /// Shield policy engine - step 5 is the only gate.
    pub policy: Arc<Engine>,
    /// Certificate workload map for bearer-first fallback authentication.
    pub workload_registry: sentin8::auth::workload_registry::WorkloadMap,
}

/// Liveness payload returned by `GET /v1/health`.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct HealthBuild {
    /// `ok` while the process is live.
    pub status: String,
    /// Service short name.
    pub service: String,
    /// Build identity.
    pub version: String,
    /// Build hash.
    pub build: String,
}

/// A deal amendment as returned by the reads.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AmendmentView {
    /// Amendment identifier.
    pub id: Uuid,
    /// The deal the amendment applies to.
    pub mortgage_id: Uuid,
    /// The new deal status the amendment applies.
    pub status: String,
    /// Amendment notes.
    pub notes: String,
    /// Attached document object keys.
    pub documents: Vec<String>,
    /// The date the amendment applies.
    pub applies_on: chrono::DateTime<chrono::Utc>,
    /// Who recorded the amendment.
    pub recorded_by: Uuid,
    /// Whether the amendment is hidden from the public view.
    pub private_hidden: bool,
}

/// An amendment create body.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AmendmentBody {
    /// The deal the amendment applies to.
    pub mortgage_id: Uuid,
    /// The new deal status the amendment applies.
    pub status: String,
    /// Amendment notes.
    pub notes: Option<String>,
    /// Attached document object keys.
    pub documents: Option<Vec<String>>,
    /// The date the amendment applies.
    pub applies_on: Option<chrono::DateTime<chrono::Utc>>,
    /// Whether the amendment is hidden from the public view.
    pub private_hidden: Option<bool>,
}

/// Amendment list query.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct AmendmentQuery {
    /// Filter by deal.
    pub mortgage_id: Option<Uuid>,
    /// Maximum rows returned (default 50).
    pub limit: Option<i64>,
}

/// The deal status vocabulary an amendment may apply.
pub const AMENDABLE_STATUSES: &[&str] = &[
    "draft",
    "posted",
    "active",
    "completed",
    "declined",
    "expired",
    "cancelled",
];

/// Validate an amendment create body.
pub fn validate_amendment(body: &AmendmentBody) -> Result<(), String> {
    if !AMENDABLE_STATUSES.contains(&body.status.trim()) {
        return Err(format!("unknown status: {}", body.status.trim()));
    }
    Ok(())
}

/// Record a deal amendment.
///
/// An amendment always applies to an existing mortgage; it never creates a
/// deal. The amendment row, the audit event and the posted outbox row are
/// written in one transaction.
///
/// # Errors
/// Returns `400` for an invalid body, `403` when the caller lacks the write
/// scope.
#[utoipa::path(
    post,
    path = "/v1/amendments",
    request_body = AmendmentBody,
    responses(
        (status = 200, description = "Recorded amendment", body = AmendmentView),
        (status = 400, description = "Invalid amendment"),
        (status = 403, description = "Missing lend8:amendments:amendments:write")
    ),
    security(("lend8:amendments:amendments:write" = [])),
    tag = "amendments"
)]
pub async fn create_amendment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<AmendmentBody>,
) -> Result<Json<AmendmentView>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "lend8:amendments:amendments:write").await?;
    validate_amendment(&body).map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    let id = Uuid::new_v4();
    let recorded_by = a
        .subject_id()
        .and_then(|s| Uuid::parse_str(&s).ok())
        .unwrap_or_else(Uuid::new_v4);
    let applies_on = body.applies_on.unwrap_or_else(chrono::Utc::now);
    let documents = body.documents.clone().unwrap_or_default();

    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let row = sqlx::query(
        "INSERT INTO amendments.amendments \
         (id, env_id, mortgage_id, status, notes, documents, applies_on, recorded_by, \
          private_hidden) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
         RETURNING id, mortgage_id, status, notes, documents, applies_on, recorded_by, \
                   private_hidden",
    )
    .bind(id)
    .bind(a.env_id())
    .bind(body.mortgage_id)
    .bind(body.status.trim())
    .bind(body.notes.as_deref().unwrap_or("").trim())
    .bind(&documents)
    .bind(applies_on)
    .bind(recorded_by)
    .bind(body.private_hidden.unwrap_or(false))
    .fetch_one(&mut *conn)
    .await
    .map_err(err_db)?;

    let payload = serde_json::json!({
        "amendment_id": id,
        "mortgage_id": body.mortgage_id,
        "status": body.status.trim(),
        "applies_on": applies_on,
    });
    sentin8::bus::outbox::insert_outbox_row(
        &mut *conn,
        a.env_id(),
        "amendments",
        "lend8:amendments:amendment:posted",
        &payload,
    )
    .await
    .map_err(|_| err_db(()))?;

    let audit = sentin8::audit::AuditEvent::builder()
        .service("lend8:amendments")
        .action(sentin8::audit::AuditAction::Create)
        .resource("amendment", id.to_string())
        .actor(a.subject(), "user")
        .tenant(sentin8::config::SYSTEM_ORG_ID, a.env_id())
        .correlation_id(String::new())
        .message("amendment recorded")
        .details(payload)
        .build();
    sentin8::audit::journal_insert(&mut *conn, &audit)
        .await
        .map_err(err_db)?;

    conn.commit().await.map_err(err_db)?;

    // Notify the recorded-by user that the amendment was applied. Bounded and
    // non-fatal.
    if let Some(http) = state.config.notify_http.as_ref() {
        let subject = "Your deal was amended";
        let message = format!("An amendment was recorded on your deal: {}.", body.status.trim());
        let _ = crate::notify::send_notice(
            http,
            &state.config.sentin8_post_url,
            a.env_id(),
            Some(recorded_by),
            None,
            subject,
            &message,
            "amendment_posted",
        )
        .await;
    }

    Ok(Json(row_to_amendment(row)))
}

/// List amendments, newest first, optionally filtered by deal.
///
/// # Errors
/// Returns `403` when the caller lacks the read scope.
#[utoipa::path(
    get,
    path = "/v1/amendments",
    params(AmendmentQuery),
    responses(
        (status = 200, description = "Amendments", body = Vec<AmendmentView>),
        (status = 403, description = "Missing lend8:amendments:amendments:read")
    ),
    security(("lend8:amendments:amendments:read" = [])),
    tag = "amendments"
)]
pub async fn list_amendments(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AmendmentQuery>,
) -> Result<Json<Vec<AmendmentView>>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "lend8:amendments:amendments:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let rows = sqlx::query(
        "SELECT id, mortgage_id, status, notes, documents, applies_on, recorded_by, \
                private_hidden \
         FROM amendments.amendments WHERE env_id = $1 \
           AND ($2::UUID IS NULL OR mortgage_id = $2) \
         ORDER BY created_at DESC LIMIT $3",
    )
    .bind(a.env_id())
    .bind(query.mortgage_id)
    .bind(limit)
    .fetch_all(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let out = rows.into_iter().map(row_to_amendment).collect();
    Ok(Json(out))
}

/// Read one amendment by identifier.
///
/// # Errors
/// Returns `404` when the amendment does not exist, `403` when the caller
/// lacks the read scope.
#[utoipa::path(
    get,
    path = "/v1/amendments/{id}",
    params(("id" = Uuid, Path, description = "Amendment identifier")),
    responses(
        (status = 200, description = "Amendment", body = AmendmentView),
        (status = 404, description = "Amendment not found"),
        (status = 403, description = "Missing lend8:amendments:amendments:read")
    ),
    security(("lend8:amendments:amendments:read" = [])),
    tag = "amendments"
)]
pub async fn get_amendment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<AmendmentView>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "lend8:amendments:amendments:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let row = sqlx::query(
        "SELECT id, mortgage_id, status, notes, documents, applies_on, recorded_by, \
                private_hidden \
         FROM amendments.amendments WHERE env_id = $1 AND id = $2",
    )
    .bind(a.env_id())
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let Some(row) = row else {
        return Err((StatusCode::NOT_FOUND, "amendment not found".into()));
    };
    Ok(Json(row_to_amendment(row)))
}

/// Map an amendment row into its wire view.
fn row_to_amendment(row: sqlx::postgres::PgRow) -> AmendmentView {
    AmendmentView {
        id: row.get("id"),
        mortgage_id: row.get("mortgage_id"),
        status: row.get("status"),
        notes: row.get("notes"),
        documents: row.get("documents"),
        applies_on: row.get("applies_on"),
        recorded_by: row.get("recorded_by"),
        private_hidden: row.get("private_hidden"),
    }
}

/// Set the transaction-local tenant context on a connection.
async fn set_tenant_context(
    conn: &mut sqlx::PgConnection,
    env_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT sentin8_set_tenant_context($1)")
        .bind(env_id)
        .execute(conn)
        .await
        .map(|_| ())
}

/// Map a database failure to a sanitized HTTP 500.
fn err_db<E>(_: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, "database error".into())
}

/// Authorize one amendments action after identity verification.
async fn authorize(
    state: &AppState,
    headers: &HeaderMap,
    action: &str,
) -> Result<crate::auth::AuthContext, (StatusCode, String)> {
    let a = crate::auth::verify(&state.workload_registry, &state.config, headers).await?;
    crate::policy::require(
        &state.policy,
        &a,
        headers,
        sentin8::shield::EvalTarget::new(action),
    )
    .await?;
    Ok(a)
}

/// Liveness probe for Captain.
#[utoipa::path(
    get,
    path = "/v1/health",
    responses((status = 200, description = "Liveness", body = HealthBuild)),
    tag = "meta"
)]
pub async fn health() -> Json<HealthBuild> {
    Json(HealthBuild {
        status: "ok".into(),
        service: "amendments".into(),
        version: sentin8::build_info::id(),
        build: sentin8::build_info::build_hash().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_valid_amendment_passes_validation() {
        let body = AmendmentBody {
            mortgage_id: Uuid::new_v4(),
            status: "completed".into(),
            notes: Some("Rate buy-down applied".into()),
            documents: Some(vec!["documents/amend-1.pdf".into()]),
            applies_on: None,
            private_hidden: None,
        };
        assert!(validate_amendment(&body).is_ok());
    }

    #[test]
    fn an_unknown_status_is_refused() {
        let body = AmendmentBody {
            mortgage_id: Uuid::new_v4(),
            status: "bogus".into(),
            notes: None,
            documents: None,
            applies_on: None,
            private_hidden: None,
        };
        assert!(validate_amendment(&body).is_err());
    }
}
