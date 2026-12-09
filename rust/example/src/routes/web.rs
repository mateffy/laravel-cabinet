use laravel::http::middleware::PreventRequestForgery;
use laravel::prelude::*;

use crate::http::handlers::{contacts, files, references};

pub fn routes(route: &mut Router) {
    route.get("/", contacts::index);
    route.get("/contacts/{contact}", contacts::show);
    route.get("/files", files::index);
    if std::env::var_os("CABINET_E2E").is_some() {
        route.post("/_e2e/references", references::attach);
    }

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
