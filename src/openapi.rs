// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Amendments
// SPDX-License-Identifier: Apache-2.0

//! OpenAPI document for Lend8:Amendments.

use crate::admin_ui;
use crate::handlers;
use utoipa::OpenApi;

/// The amendments service's HTTP contract.
#[derive(OpenApi)]
#[openapi(
    paths(
        handlers::health,
        handlers::create_amendment,
        handlers::list_amendments,
        handlers::get_amendment,
        admin_ui::get_admin_ui,
        admin_ui::admin_overview,
        admin_ui::admin_amendments,
        admin_ui::admin_create_amendment,
        admin_ui::admin_settings,
    ),
    components(schemas(
        handlers::HealthBuild,
        handlers::AmendmentView,
        handlers::AmendmentBody,
    )),
    tags(
        (name = "amendments", description = "Lend8:Amendments - deal amendment records"),
        (name = "meta", description = "Liveness"),
        (name = "admin-ui", description = "SDUI admin UI"),
    )
)]
pub struct AmendmentsOpenApi;
