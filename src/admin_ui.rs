// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Amendments
// SPDX-License-Identifier: Apache-2.0

//! Lend8:Amendments operator surface - SDUI page and data definitions
//! (`DESIGN.md` §4).

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use sentin8::sdui::page::{AdminPage, AdminUiPage};
use sentin8::sdui::response::AdminUiResponse;
use sentin8::sdui::widget::{
    FormFieldOption, FormFieldType, FormMethod, SduiWidget, TextAlign, WidgetCard, WidgetDataTable,
    WidgetDataTableColumn, WidgetForm, WidgetFormField, WidgetText, WidgetTextType,
};
use sqlx::Row;
use uuid::Uuid;

use crate::handlers::AppState;

/// Scopes that may open the amendments operator surface.
const READ_SCOPES: &[&str] = &[
    "lend8:amendments:amendments:read",
    "lend8:amendments:amendments:write",
];

/// Authorize any one of the given Shield actions after identity verification.
async fn authorize_any(
    state: &AppState,
    headers: &HeaderMap,
    actions: &[&str],
) -> Result<crate::auth::AuthContext, (StatusCode, String)> {
    let a = crate::auth::verify(&state.workload_registry, &state.config, headers).await?;
    let mut last = None;
    for action in actions {
        match crate::policy::require(
            &state.policy,
            &a,
            headers,
            sentin8::shield::EvalTarget::new(*action),
        )
        .await
        {
            Ok(_) => return Ok(a),
            Err(error) => last = Some(error),
        }
    }
    Err(last.unwrap_or((
        StatusCode::FORBIDDEN,
        "missing a lend8:amendments read scope".into(),
    )))
}

fn db_err() -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, "database error".into())
}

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

fn text_value(value: &serde_json::Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn col(key: &str, label: &str, sortable: bool) -> WidgetDataTableColumn {
    WidgetDataTableColumn {
        key: key.into(),
        label: label.into(),
        sortable,
        width: None,
        format: None,
    }
}

fn table(columns: Vec<WidgetDataTableColumn>, endpoint: &str, empty: &str) -> SduiWidget {
    SduiWidget::DataTable(WidgetDataTable {
        columns,
        data_endpoint: endpoint.into(),
        sortable: true,
        filterable: true,
        page_size: 50,
        empty_message: Some(empty.into()),
        row_link: None,
        row_actions: vec![],
    })
}

fn card(title: &str, body: &str) -> SduiWidget {
    SduiWidget::Card(WidgetCard {
        title: Some(title.into()),
        subtitle: None,
        children: vec![SduiWidget::Text(WidgetText {
            text: body.into(),
            text_type: WidgetTextType::Body,
            align: TextAlign::Left,
            max_lines: None,
        })],
        actions: vec![],
    })
}

fn form_field(
    key: &str,
    label: &str,
    field_type: FormFieldType,
    required: bool,
    placeholder: Option<&str>,
    help_text: Option<&str>,
) -> WidgetFormField {
    WidgetFormField {
        key: key.into(),
        label: label.into(),
        field_type,
        required,
        placeholder: placeholder.map(Into::into),
        default_value: None,
        options: None,
        validation: None,
        width: None,
        help_text: help_text.map(Into::into),
        visible_if: None,
    }
}

/// Build a select field with its explicit option list.
///
/// A select renders a dropdown from `options`; a select with no options
/// paints an empty menu, so every select declares its vocabulary here.
fn select_field(key: &str, label: &str, options: &[(&str, &str)]) -> WidgetFormField {
    let mut field = form_field(key, label, FormFieldType::Select, true, None, None);
    field.options = Some(
        options
            .iter()
            .map(|(value, text)| FormFieldOption {
                value: (*value).into(),
                label: (*text).into(),
            })
            .collect(),
    );
    field
}

/// Resolve one admin page definition, or `None` for an unknown route.
pub fn page_definition(page: &str) -> Option<AdminUiPage> {
    match page {
        "overview" => Some(
            AdminPage::new("Amendments Overview")
                .widget(card(
                    "Deal amendments",
                    "Lend8:Amendments records a change applied to an existing deal: the new \
                 status, notes, documents and the date the amendment applies. An amendment \
                 never creates a deal.",
                ))
                .widget(table(
                    vec![col("metric", "Metric", true), col("value", "Value", true)],
                    "/overview",
                    "No amendment activity yet.",
                ))
                .build(),
        ),
        "amendments" => Some(
            AdminPage::new("Amendments")
                .widget(card(
                    "Amendment records",
                    "Every amendment names the mortgage it applies to and records the status, \
                 notes and attached document keys.",
                ))
                .widget(table(
                    vec![
                        col("mortgage_id", "Deal", false),
                        col("status", "Status", true),
                        col("notes", "Notes", false),
                        col("applies_on", "Applies", true),
                    ],
                    "/amendments",
                    "No amendments recorded yet.",
                ))
                .build(),
        ),
        "amendments/new" => Some(
            AdminPage::new("New Amendment")
                .widget(card(
                    "Amendment entry",
                    "Record an amendment against an existing deal. The status is the deal \
                 status the amendment applies; documents are comma-separated object keys.",
                ))
                .widget(SduiWidget::Form(WidgetForm {
                    fields: vec![
                        form_field(
                            "mortgage_id",
                            "Deal identifier",
                            FormFieldType::Text,
                            true,
                            Some("00000000-0000-0000-0000-000000000010"),
                            None,
                        ),
                        select_field(
                            "status",
                            "Status",
                            &[
                                ("draft", "Draft"),
                                ("posted", "Posted"),
                                ("active", "Active"),
                                ("completed", "Completed"),
                                ("declined", "Declined"),
                                ("expired", "Expired"),
                                ("cancelled", "Cancelled"),
                            ],
                        ),
                        form_field(
                            "notes",
                            "Notes",
                            FormFieldType::Text,
                            false,
                            Some("Rate buy-down applied"),
                            None,
                        ),
                        form_field(
                            "documents",
                            "Documents",
                            FormFieldType::Text,
                            false,
                            Some("documents/amend-1.pdf"),
                            Some("Comma-separated object keys"),
                        ),
                    ],
                    submit_endpoint: "/v1/admin/amendments".into(),
                    submit_label: "Record amendment".into(),
                    cancel_label: "Cancel".into(),
                    method: FormMethod::Post,
                }))
                .build(),
        ),
        "settings" => Some(
            AdminPage::new("Amendments Settings")
                .widget(card(
                    "Amendment posture",
                    "An amendment always references an existing deal. The recorded status moves \
                 the deal through the lifecycle matrix on its owning service.",
                ))
                .widget(table(
                    vec![col("key", "Setting", true), col("value", "Value", false)],
                    "/settings",
                    "No settings.",
                ))
                .build(),
        ),
        _ => None,
    }
}

/// `GET /v1/admin/ui/{page}` - SDUI page definitions for the amendments
/// surface.
///
/// # Errors
/// Returns `403` when the caller holds no amendments read scope and `404` for
/// an unknown page route.
#[utoipa::path(
    get,
    path = "/v1/admin/ui/{page}",
    params(("page" = String, Path, description = "Admin UI page route")),
    responses(
        (status = 200, description = "SDUI page definition", body = sentin8::sdui::AdminUiResponse),
        (status = 403, description = "Caller lacks a lend8:amendments read scope"),
        (status = 404, description = "Unknown page")
    ),
    security(("lend8:amendments:amendments:read" = [])),
    tag = "admin-ui"
)]
pub async fn get_admin_ui(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(page): Path<String>,
) -> Result<Json<AdminUiResponse>, (StatusCode, String)> {
    let _ = authorize_any(&state, &headers, READ_SCOPES).await?;
    let Some(def) = page_definition(&page) else {
        return Err((
            StatusCode::NOT_FOUND,
            format!("Unknown admin UI page: {page}"),
        ));
    };
    Ok(Json(AdminUiResponse::page(def)))
}

/// `GET /v1/admin/overview` - the amendment counters.
#[utoipa::path(
    get,
    path = "/v1/admin/overview",
    responses(
        (status = 200, description = "Overview metrics"),
        (status = 403, description = "Caller lacks a lend8:amendments read scope")
    ),
    security(("lend8:amendments:amendments:read" = [])),
    tag = "admin-ui"
)]
pub async fn admin_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize_any(&state, &headers, READ_SCOPES).await?;
    let env_id = a.env_id();
    let mut conn = state.pool.begin().await.map_err(|_| db_err())?;
    set_tenant_context(&mut conn, env_id)
        .await
        .map_err(|_| db_err())?;
    let metrics: Vec<(&str, &str)> = vec![
        (
            "Amendments",
            "SELECT count(*)::BIGINT FROM amendments.amendments WHERE env_id = $1",
        ),
        (
            "Deals amended",
            "SELECT count(DISTINCT mortgage_id)::BIGINT FROM amendments.amendments WHERE env_id = $1",
        ),
        (
            "Documents attached",
            "SELECT COALESCE(SUM(cardinality(documents)), 0)::BIGINT FROM amendments.amendments WHERE env_id = $1",
        ),
    ];
    let mut rows = Vec::with_capacity(metrics.len());
    for (metric, sql) in metrics {
        let value: i64 = sqlx::query_scalar(sql)
            .bind(env_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(|_| db_err())?;
        rows.push(serde_json::json!({ "id": metric, "metric": metric, "value": value }));
    }
    conn.commit().await.map_err(|_| db_err())?;
    Ok(Json(serde_json::Value::Array(rows)))
}

/// `GET /v1/admin/amendments` - the amendment rows.
#[utoipa::path(
    get,
    path = "/v1/admin/amendments",
    responses(
        (status = 200, description = "Amendments"),
        (status = 403, description = "Caller lacks a lend8:amendments read scope")
    ),
    security(("lend8:amendments:amendments:read" = [])),
    tag = "admin-ui"
)]
pub async fn admin_amendments(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize_any(&state, &headers, READ_SCOPES).await?;
    let env_id = a.env_id();
    let mut conn = state.pool.begin().await.map_err(|_| db_err())?;
    set_tenant_context(&mut conn, env_id)
        .await
        .map_err(|_| db_err())?;
    let rows = sqlx::query(
        "SELECT id, mortgage_id, status, notes, applies_on \
         FROM amendments.amendments WHERE env_id = $1 ORDER BY created_at DESC LIMIT 200",
    )
    .bind(env_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(|_| db_err())?;
    conn.commit().await.map_err(|_| db_err())?;
    let out: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            let id: Uuid = row.get("id");
            let mortgage_id: Uuid = row.get("mortgage_id");
            serde_json::json!({
                "id": id.to_string(),
                "mortgage_id": mortgage_id.to_string(),
                "status": row.get::<String, _>("status"),
                "notes": row.get::<String, _>("notes"),
                "applies_on": row.get::<chrono::DateTime<chrono::Utc>, _>("applies_on").to_rfc3339(),
            })
        })
        .collect();
    Ok(Json(serde_json::Value::Array(out)))
}

/// `POST /v1/admin/amendments` - record an amendment from the SDUI form.
#[utoipa::path(
    post,
    path = "/v1/admin/amendments",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "Redirect to amendments"),
        (status = 400, description = "Invalid form input"),
        (status = 403, description = "Caller lacks lend8:amendments:amendments:write")
    ),
    security(("lend8:amendments:amendments:write" = [])),
    tag = "admin-ui"
)]
pub async fn admin_create_amendment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<AdminUiResponse>, (StatusCode, String)> {
    let _ = authorize_any(&state, &headers, &["lend8:amendments:amendments:write"]).await?;
    let mortgage_raw = text_value(&body["mortgage_id"])
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "mortgage_id is required".to_string()))?;
    let mortgage_id = Uuid::parse_str(&mortgage_raw)
        .map_err(|_| (StatusCode::BAD_REQUEST, "mortgage_id must be a UUID".to_string()))?;
    let documents = text_value(&body["documents"]).map(|raw| {
        raw.split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
    });
    let request = crate::handlers::AmendmentBody {
        mortgage_id,
        status: text_value(&body["status"])
            .ok_or_else(|| (StatusCode::BAD_REQUEST, "status is required".to_string()))?,
        notes: text_value(&body["notes"]),
        documents,
        applies_on: None,
        private_hidden: None,
    };
    let _ = crate::handlers::create_amendment(State(state), headers, Json(request)).await?;
    Ok(Json(AdminUiResponse::redirect("amendments")))
}

/// `GET /v1/admin/settings` - the amendments posture rows.
#[utoipa::path(
    get,
    path = "/v1/admin/settings",
    responses(
        (status = 200, description = "Settings"),
        (status = 403, description = "Caller lacks a lend8:amendments read scope")
    ),
    security(("lend8:amendments:amendments:read" = [])),
    tag = "admin-ui"
)]
pub async fn admin_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize_any(&state, &headers, READ_SCOPES).await?;
    let rows = vec![
        serde_json::json!({
            "id": "environment",
            "key": "Environment",
            "value": a.env_id().to_string(),
        }),
        serde_json::json!({
            "id": "target",
            "key": "Target",
            "value": "an amendment always applies to an existing deal",
        }),
        serde_json::json!({
            "id": "documents",
            "key": "Documents",
            "value": "object keys only - document content lives in Sentin8:Storage",
        }),
    ];
    Ok(Json(serde_json::Value::Array(rows)))
}
