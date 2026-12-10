use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::http::middleware::wordpress::{WordPressClient, behind_wordpress};
use crate::http::middleware::{HandleInertiaRequests, example_middleware};
use crate::models::User;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_services(|app| {
            app.instance(WordPressClient::new());
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                // The public site runs outside the `web` group, so it sets no cookies.
                .routes(routes::site::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, _| {
            // In an orb, the portal's proxy connects over loopback and ends TLS.
            // Laravel Cloud trusts its own proxy unless proxies are listed, so
            // list none there.
            if std::env::var_os("LARAVEL_CLOUD").is_none() {
                middleware.trust_proxies(["127.0.0.0/8", "::1"]);
            }
            // First, so WordPress gets requests before anything reads or
            // changes them, and its responses come back untouched.
            middleware.prepend(behind_wordpress);
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(example_middleware);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
