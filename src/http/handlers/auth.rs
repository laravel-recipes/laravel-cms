use laravel::auth::{Auth, Passwords};
use laravel::db::{self, col, values};
use laravel::hash::Password;
use laravel::inertia::{self, Inertia, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};

use crate::http::handlers::admin;
use crate::models::User;
use crate::wordpress;

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

#[laravel::auth::page(login)]
pub async fn show() -> Page {
    inertia::render("admin/Login", props! {})
}

pub async fn login(auth: Auth<User>, login: ValidRequest<Login>) -> laravel::Result<Redirect> {
    let limit = Limit::per_minute(5);
    let key = format!("login:{}|{}", login.email, login.request().ip());
    rate_limit::check(&key, limit).await??;

    let Some((user, upgrade)) = credentials(&auth, &login).await? else {
        rate_limit::hit(&key, limit).await?;
        invalid!(email => "These credentials do not match our records.");
    };
    rate_limit::clear(&key).await?;

    auth.login(&user).remember(login.remember).await?;
    if upgrade {
        // A Laravel hash replaces the WordPress one, and this is the last time the
        // WordPress hash is checked.
        auth.update_password(&login.password).await?;
        db::table("users")
            .filter(col("id").eq(user.id))
            .update(values! { legacy_password: None::<String> })
            .await?;
    }

    Ok(Redirect::intended(admin::home, ()))
}

/// The user these credentials belong to, and whether they matched a WordPress hash.
/// A user who has a Laravel hash logs in with it alone, so the WordPress hash an
/// import keeps refreshing never undoes a password changed here.
async fn credentials(auth: &Auth<User>, login: &Login) -> laravel::Result<Option<(User, bool)>> {
    if let Some(user) = auth.validate(&login.email, &login.password).await? {
        return Ok(Some((user, false)));
    }
    let Some(user) = User::first_where(User::email.eq(&login.email)).await? else {
        return Ok(None);
    };
    let legacy = match &user.legacy_password {
        Some(hash) if user.password.as_str().is_empty() => hash,
        _ => return Ok(None),
    };
    let matched = wordpress::password::check(login.password.as_str(), legacy).await;
    Ok(matched.then_some((user, true)))
}

#[laravel::input]
#[validate(anyone)]
pub struct ForgotPassword {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
}

pub async fn show_forgot_password() -> Page {
    inertia::render("admin/ForgotPassword", props! {})
}

/// Imported users whose WordPress hash the import couldn't read start here.
pub async fn send_reset_link(
    passwords: Passwords<User>,
    Valid(form): Valid<ForgotPassword>,
) -> laravel::Result<Redirect> {
    passwords.send_reset_link(&form.email).await?;
    Ok(Redirect::back().with("status", "If that email has an account, we've sent it a reset link."))
}

#[laravel::input]
#[validate(anyone)]
pub struct ResetPassword {
    #[validate(required)]
    token: String,
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required, password, confirmed)]
    password: Password,
}

#[laravel::query]
pub struct ResetLink {
    #[default]
    email: String,
}

#[laravel::auth::page(reset_password)]
pub async fn show_reset_password(Params(token): Params<String>, Query(ResetLink { email }): Query<ResetLink>) -> Page {
    inertia::render("admin/ResetPassword", props! { "token" => token, "email" => email })
}

pub async fn reset_password(
    passwords: Passwords<User>,
    Valid(form): Valid<ResetPassword>,
) -> laravel::Result<Redirect> {
    let user = passwords.reset(&form.email, &form.token, &form.password).await?;
    // The new password replaces the WordPress one for good.
    db::table("users")
        .filter(col("id").eq(user.id))
        .update(values! { legacy_password: None::<String> })
        .await?;
    Ok(redirect!(show).with("status", "Your password has been reset."))
}

pub async fn logout(auth: Auth<User>, inertia: Inertia) -> laravel::Result<Redirect> {
    auth.logout().await?;
    inertia.clear_history();
    Ok(redirect!(show))
}
