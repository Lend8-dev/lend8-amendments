// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Amendments
// SPDX-License-Identifier: Apache-2.0

//! Router drift guard.

use sentin8::shell::drift_guard::{assert_openapi_covers_router, served_routes, spec_pairs};

#[tokio::test]
async fn openapi_spec_covers_every_served_route() {
    let router: axum::Router<lend8_amendments::handlers::AppState> =
        lend8_amendments::server::routes(axum::Router::new());
    let served = served_routes(&router);
    let pairs = spec_pairs(
        &<lend8_amendments::openapi::AmendmentsOpenApi as sentin8::openapi::OpenApi>::openapi(),
    );
    assert_openapi_covers_router(&served, &pairs, &[]);
}

#[test]
fn registration_declares_service() {
    let reg = lend8_amendments::registration::service_info();
    assert_eq!(
        reg,
        (
            "lend8:amendments",
            "lend8-amendments",
            "/v1/health",
            "/openapi.json"
        )
    );
}
