use laravel::auth::Authenticated;
use laravel::db::{self, col};
use laravel::inertia::{self, Page, props};

use crate::models::User;

/// Where users land after logging in, until the admin has more to show.
#[laravel::auth::page(home)]
pub async fn home(user: Authenticated<User>) -> laravel::Result<Page> {
    let moderates = matches!(user.role.as_str(), "administrator" | "editor");
    let pending = match moderates {
        true => Some(
            db::table("comments")
                .filter(col("status").eq("pending"))
                .filter(col("type").eq("comment"))
                .count()
                .await?,
        ),
        false => None,
    };
    Ok(inertia::render(
        "admin/Home",
        props! { "name" => &user.name, "role" => &user.role, "pending" => pending },
    ))
}
