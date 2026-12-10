use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use crate::http::handlers::{admin, auth};

/// The admin. These routes run in the `web` group, so they set session cookies and
/// the edge cache passes them through.
pub fn routes(route: &mut Router) {
    route.prefix("/admin").group(|route| {
        route.middleware(RedirectIfAuthenticated).group(|route| {
            route.get("/login", auth::show);
            route.post("/login", auth::login);
        });
        route.middleware(Authenticate).group(|route| {
            route.get("/", admin::home);
            route.post("/logout", auth::logout);
        });
    });
}
