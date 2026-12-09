use laravel::http::middleware::PreventRequestForgery;
use laravel::prelude::*;

use crate::http::handlers::entries;

pub fn routes(route: &mut Router) {
    route.get("/", entries::home);

    // Every other URL belongs to the site's content, so entries answer them.
    route
        .fallback(entries::show)
        .without_middleware::<PreventRequestForgery>();
}
