use laravel::auth::ResetPasswordEmail;
use laravel::db::{self, values};
use laravel::mail;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

// Hashes WordPress 7.2 made for this password, with `wp_hash_password` and phpass.
const PASSWORD: &str = "Tr0ub4dor & 3 ünïcode";
const WP_HASH: &str = "$wp$2y$10$IyM2kV8wOaP7f9jKE2yXpuCs/vRdHMlLLbOCEET.dMNA/foUSad1K";
const PHPASS_HASH: &str = "$P$BjRrgJS3BcwInKvaXr4wZHNvSlqYcY.";

#[derive(db::FromRow)]
struct Hashes {
    password: String,
    legacy_password: Option<String>,
}

/// An imported user, as the importer leaves them, optionally with a Laravel hash.
async fn imported(legacy: &str, password: Option<&str>) -> laravel::Result<()> {
    let password = match password {
        Some(password) => laravel::hash::make(password).await?.into_string(),
        None => String::new(),
    };
    db::table("users")
        .insert(values! {
            id: 3, login: "ed", name: "Ed", email: "ed@acme.test", role: "editor",
            password: password, legacy_password: legacy,
            created_at: Timestamp::now(), updated_at: Timestamp::now(),
        })
        .await?;
    Ok(())
}

async fn hashes() -> laravel::Result<Hashes> {
    Ok(db::query!("SELECT password, legacy_password FROM users WHERE id = 3")
        .select_one_as()
        .await?
        .expect("the user"))
}

async fn log_in(app: &Application, password: &str) -> TestResponse {
    app.post("/admin/login")
        .form([("email", "Ed@Acme.test"), ("password", password)])
        .await
}

#[laravel::test]
async fn a_wordpress_password_works_once_and_becomes_a_laravel_hash(app: Application) -> laravel::Result<()> {
    imported(WP_HASH, None).await?;

    log_in(&app, PASSWORD)
        .await
        .assert_redirect_to("/admin")
        .assert_authenticated();

    let hashes = hashes().await?;
    assert!(hashes.password.starts_with("$2y$"), "{}", hashes.password);
    assert_eq!(hashes.legacy_password, None);
    // From now on, Laravel's own check logs Ed in.
    log_in(&app, PASSWORD)
        .await
        .assert_redirect_to("/admin")
        .assert_authenticated();
    Ok(())
}

#[laravel::test]
async fn a_wrong_password_leaves_the_wordpress_hash_alone(app: Application) -> laravel::Result<()> {
    imported(PHPASS_HASH, None).await?;

    log_in(&app, "Tr0ub4dor & 3 unicode")
        .await
        .assert_invalid(&["email"])
        .assert_guest();
    assert_eq!(hashes().await?.legacy_password.as_deref(), Some(PHPASS_HASH));

    log_in(&app, PASSWORD)
        .await
        .assert_redirect_to("/admin")
        .assert_authenticated();
    Ok(())
}

/// Imports keep refreshing `legacy_password` until cutover, so it must not let an
/// old WordPress password back in once the user has a password here.
#[laravel::test]
async fn a_password_set_here_replaces_the_wordpress_one(app: Application) -> laravel::Result<()> {
    imported(WP_HASH, Some("a new password")).await?;

    log_in(&app, PASSWORD).await.assert_invalid(&["email"]).assert_guest();
    log_in(&app, "a new password")
        .await
        .assert_redirect_to("/admin")
        .assert_authenticated();
    Ok(())
}

#[laravel::test]
async fn the_admin_is_for_logged_in_users(app: Application) -> laravel::Result<()> {
    app.get("/admin").await.assert_redirect_to("/admin/login");
    Ok(())
}

/// Users the import brought over without a readable hash, or who forgot their
/// WordPress password, set one by email, and the WordPress hash stops counting.
#[laravel::test]
async fn imported_users_can_set_a_password_by_email(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    imported(WP_HASH, None).await?;

    app.post("/admin/forgot-password")
        .form([("email", "Ed@Acme.test")])
        .await
        .assert_redirect();
    let emails = mail.queued::<ResetPasswordEmail>();
    assert_eq!(emails.len(), 1);
    let token = emails[0].mailable().token.clone();

    app.post("/admin/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", "Ed@Acme.test"),
            ("password", "a brand new password"),
            ("password_confirmation", "a brand new password"),
        ])
        .await
        .assert_redirect_to("/admin/login");

    assert_eq!(hashes().await?.legacy_password, None);
    log_in(&app, PASSWORD).await.assert_invalid(&["email"]).assert_guest();
    log_in(&app, "a brand new password")
        .await
        .assert_redirect_to("/admin")
        .assert_authenticated();
    Ok(())
}
