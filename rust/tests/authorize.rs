//! `authorize_request`, `AllowAll`, and an app without an authorizer.

mod common;

use cabinet::CabinetServiceProvider;
use laravel::testing::prelude::*;

#[laravel::test]
async fn allow_all_allows_the_request() {
    let app = common::configure_without_database(CabinetServiceProvider::new().authorize(cabinet::AllowAll))
        .with_env("CABINET_ROUTES", "false")
        .create();
    app.get("/_test/authorize").await.assert_no_content();
}

#[laravel::test]
async fn without_an_authorizer_the_request_is_forbidden() {
    let app = common::configure_without_database(CabinetServiceProvider::new())
        .with_env("CABINET_ROUTES", "false")
        .create();
    app.get("/_test/authorize").await.assert_forbidden();
}
