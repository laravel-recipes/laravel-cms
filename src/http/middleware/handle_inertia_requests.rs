use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::{categories, comments, media};
use crate::models::User;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        // The admin screens the user may open, so the menu shows only those, as WordPress's does.
        let user: Option<User> = request.user().await?;
        let can = user.map(|user| {
            json!({
                "moderate_comments": comments::can_moderate(&user),
                "manage_categories": categories::can_manage(&user),
                "upload_files": media::can_upload(&user),
            })
        });
        Ok(props! {
            can => can,
            name => laravel::config().app.name.clone(),
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
