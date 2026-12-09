use laravel::http::middleware::PreventRequestForgery;
use laravel::prelude::*;

use crate::http::handlers::{contacts, files};

pub fn routes(route: &mut Router) {
    route.get("/", contacts::index);
    route.get("/contacts/{contact}", contacts::show);
    route.get("/files", files::index);

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
