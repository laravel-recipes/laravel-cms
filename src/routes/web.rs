use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use crate::http::handlers::{admin, admin_entries, auth, categories, comments, media};

/// The admin. These routes run in the `web` group, so they set session cookies and
/// the edge cache passes them through.
pub fn routes(route: &mut Router) {
    route.prefix("/admin").group(|route| {
        route.middleware(RedirectIfAuthenticated).group(|route| {
            route.get("/login", auth::show);
            route.post("/login", auth::login);
            route.get("/forgot-password", auth::show_forgot_password);
            route.post("/forgot-password", auth::send_reset_link);
            route.get("/reset-password/{token}", auth::show_reset_password);
            route.post("/reset-password", auth::reset_password);
        });
        route.middleware(Authenticate).group(|route| {
            route.get("/", admin::home);
            route.post("/logout", auth::logout);
            route.get("/entries", admin_entries::index);
            route.get("/entries/{entry}/edit", admin_entries::edit);
            route.put("/entries/{entry}", admin_entries::update);
            route.post("/entries/{entry}/autosave", admin_entries::autosave);
            route.get("/categories", categories::index);
            route.post("/categories", categories::store);
            route.get("/categories/{category}/edit", categories::edit);
            route.put("/categories/{category}", categories::update);
            route.delete("/categories/{category}", categories::destroy);
            route.get("/comments", comments::index);
            route.post("/comments/{comment}", comments::update);
            route.delete("/comments/{comment}", comments::destroy);
            route.get("/media", media::index);
            route.get("/media/library", media::library);
            route.post("/media", media::store);
            route.put("/media/{media}", media::update);
            route.delete("/media/{media}", media::destroy);
        });
    });
}
