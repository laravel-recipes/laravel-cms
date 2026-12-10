use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};

use crate::models::User;

/// Where users land after logging in, until the admin has more to show.
#[laravel::auth::page(home)]
pub async fn home(user: Authenticated<User>) -> Page {
    inertia::render("admin/Home", props! { "name" => &user.name, "role" => &user.role })
}
