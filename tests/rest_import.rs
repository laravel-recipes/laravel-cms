use std::sync::atomic::{AtomicBool, Ordering};

use laravel::db::{self, values};
use laravel::http::client::{self, Request};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// Whether WordPress has taken a second comment, as it can while the CMS is
/// imported every minute before cutover.
static SECOND_COMMENT: AtomicBool = AtomicBool::new(false);

fn over_rest() -> Application {
    app::testing::configure()
        .with_envs([
            ("WORDPRESS_URL", "https://wp.test"),
            ("WORDPRESS_USERNAME", "admin"),
            ("WORDPRESS_APP_PASSWORD", "app password"),
        ])
        .create()
}

/// A WordPress with two category-tagged posts, one password-protected, and one user, optionally running the
/// Laravel CMS Export plugin. Its category has term ID 2 but term taxonomy ID 7,
/// as on any site where WordPress's two IDs have drifted apart.
fn wordpress(with_export: bool) -> client::HttpFake {
    wordpress_with(with_export, false)
}

/// The same WordPress. With plain permalinks, `/wp-json/` shows the front page
/// and the API answers only on `?rest_route=`.
fn wordpress_with(with_export: bool, plain_permalinks: bool) -> client::HttpFake {
    client::fake().with("wp.test/*", move |request: &Request| -> client::FakeHandler {
        let url = request.url();
        let path = if plain_permalinks {
            if url.contains("/wp-json") {
                return "<!DOCTYPE html><html><body>Acme</body></html>".into();
            }
            let route = url.split("rest_route=").nth(1).unwrap_or_default();
            route.split('&').next().unwrap_or_default()
        } else {
            let path = url.split("/wp-json").nth(1).unwrap_or_default();
            path.split('?').next().unwrap_or_default()
        };
        let mut namespaces = vec!["wp/v2"];
        if with_export {
            namespaces.push("laravel-cms/v1");
        }
        let body: Value = match path {
            "/" => json!({
                "url": "https://wp.test", "home": "https://wp.test", "namespaces": namespaces,
                "authentication": { "application-passwords": { "endpoints": {} } },
            }),
            "/wp/v2/settings" => json!({ "title": "Acme", "show_on_front": "posts" }),
            "/wp/v2/types" => json!({
                "post": { "rest_namespace": "wp/v2", "rest_base": "posts", "taxonomies": ["category"] },
            }),
            "/wp/v2/taxonomies" => json!({
                "category": { "rest_namespace": "wp/v2", "rest_base": "categories" },
            }),
            "/wp/v2/posts" => json!([{
                "id": 10, "slug": "hello", "status": "publish", "parent": 0, "author": 1, "menu_order": 0,
                "comment_status": "open",
                "title": { "raw": "Hello" }, "content": { "raw": "<p>Hi.</p>" }, "excerpt": { "raw": "" },
                "date_gmt": "2026-12-01T09:00:00", "modified_gmt": "2026-12-01T09:00:00",
                "categories": [2], "meta": {}, "featured_media": 0, "template": "",
                "permalink_template": "https://wp.test/%postname%/",
            }, {
                "id": 11, "slug": "secret", "status": "publish", "password": "hunter2", "parent": 0, "author": 1,
                "menu_order": 0, "title": { "raw": "Secret" }, "content": { "raw": "<p>Only for clients.</p>" },
                "excerpt": { "raw": "" }, "date_gmt": "2026-12-02T09:00:00", "modified_gmt": "2026-12-02T09:00:00",
                "categories": [2], "meta": {}, "featured_media": 0, "template": "",
                "permalink_template": "https://wp.test/%postname%/",
            }]),
            // A saved revision and the user's autosave, which WordPress also keeps as a revision.
            "/wp/v2/posts/10/revisions" => json!([10, 11].map(|n| {
                let (id, slug) = if n == 10 {
                    (30, "10-revision-v1")
                } else {
                    (31, "10-autosave-v1")
                };
                json!({
                    "id": id, "slug": slug, "author": 1, "title": { "raw": "Hello" },
                    "content": { "raw": "<p>Hi.</p>" }, "excerpt": { "raw": "" },
                    "date_gmt": "2026-12-01T09:00:00", "modified_gmt": "2026-12-01T09:00:00",
                })
            })),
            "/wp/v2/media" => json!([{
                "id": 12, "slug": "boiler", "title": { "raw": "Boiler" }, "caption": { "raw": "" },
                "description": { "raw": "" }, "alt_text": "", "mime_type": "image/jpeg", "author": 1, "post": 10,
                "source_url": "https://wp.test/wp-content/uploads/2026/12/boiler-scaled.jpg",
                "date_gmt": "2026-12-01T09:00:00", "modified_gmt": "2026-12-01T09:00:00",
                "media_details": {
                    "file": "2026/12/boiler-scaled.jpg", "width": 2560, "height": 1707,
                    "sizes": {
                        "medium": {
                            "file": "boiler-300x200.jpg", "width": 300, "height": 200, "mime_type": "image/jpeg",
                            "source_url": "https://wp.test/wp-content/uploads/2026/12/boiler-300x200.jpg",
                        },
                        "full": {
                            "file": "boiler-scaled.jpg", "width": 2560, "height": 1707, "mime_type": "image/jpeg",
                            "source_url": "https://wp.test/wp-content/uploads/2026/12/boiler-scaled.jpg",
                        },
                    },
                },
            }]),
            "/wp/v2/categories" => json!([
                { "id": 2, "name": "News", "slug": "news", "description": "", "parent": 0 },
            ]),
            "/wp/v2/users" => json!([{
                "id": 1, "username": "ed", "name": "Ed", "email": "Ed@Acme.test",
                "roles": ["editor"], "registered_date": "2026-01-01T00:00:00+00:00",
            }]),
            "/laravel-cms/v1/site" => json!({
                "users": [{ "id": 1, "password": "$wp$2y$10$exportedhash" }],
                "terms": [{ "term_id": 2, "taxonomy": "category", "term_taxonomy_id": 7 }],
                "options": { "permalink_structure": "/%postname%/", "default_category": "2" },
                "hidden_types": { "wpcf7_contact_form": 2 },
            }),
            // WordPress lists comments by status; these are approved.
            "/wp/v2/comments" if url.contains("status=all") => {
                let comment = |id: i64, name: &str| {
                    json!({
                        "id": id, "post": 10, "parent": 0, "author": 0, "author_name": name,
                        "author_email": format!("{}@example.test", name.to_lowercase()), "author_url": "",
                        "content": { "raw": format!("By {name} in WordPress.") }, "status": "approved",
                        "type": "comment", "date_gmt": "2026-12-03T09:00:00",
                    })
                };
                match SECOND_COMMENT.load(Ordering::SeqCst) {
                    true => json!([comment(1, "Ana"), comment(2, "Ben")]),
                    false => json!([comment(1, "Ana")]),
                }
            }
            "/laravel-cms/v1/meta" => json!({
                "meta": [[10, "_yoast_wpseo_title", "Hello from Yoast"]], "next": null,
            }),
            _ => json!([]),
        };
        body.into()
    })
}

#[derive(db::FromRow)]
struct User {
    email: String,
    password: String,
    legacy_password: Option<String>,
    role: String,
}

async fn user() -> laravel::Result<User> {
    Ok(
        db::query!("SELECT email, password, legacy_password, role FROM users WHERE id = 1")
            .select_one_as()
            .await?
            .expect("the imported user"),
    )
}

#[derive(db::FromRow)]
struct EntryTerm {
    term_id: i64,
}

#[derive(db::FromRow)]
struct Seo {
    seo_title: Option<String>,
}

#[laravel::test(app = over_rest)]
async fn the_export_plugin_supplies_what_the_rest_api_hides(app: Application) -> laravel::Result<()> {
    let _wordpress = wordpress(true);
    // Ed has logged in to the CMS before, so he has a Laravel hash.
    db::table("users")
        .insert(values! { id: 1, login: "ed", name: "Ed", email: "ed@acme.test", password: "$2y$10$laravel" })
        .await?;
    // An earlier import, before autosaves were told apart, kept the autosave as a revision.
    db::table("entry_revisions")
        .insert(values! { id: 31, entry_id: 10, title: "Hello", content: "<p>Typing</p>", excerpt: "" })
        .await?;

    app.command("wp:import")
        .await
        .assert_successful()
        .assert_output_contains("2 `wpcf7_contact_form` posts weren't imported");

    let user = user().await?;
    assert_eq!(user.legacy_password.as_deref(), Some("$wp$2y$10$exportedhash"));
    assert_eq!(user.password, "$2y$10$laravel");
    assert_eq!(user.email, "ed@acme.test");
    // Terms are keyed by WordPress's term taxonomy ID, not its term ID.
    let terms: Vec<EntryTerm> = db::query!("SELECT term_id FROM entry_terms WHERE entry_id = 10")
        .select_as()
        .await?;
    assert_eq!(terms.iter().map(|t| t.term_id).collect::<Vec<_>>(), [7]);
    // So is the default category, which WordPress names by term ID.
    let default: Option<Value> = db::query!("SELECT value FROM settings WHERE key = 'default_category'")
        .scalar()
        .await?;
    assert_eq!(default, Some(json!("7")));
    let seo: Option<Seo> = db::query!("SELECT seo_title FROM entries WHERE id = 10")
        .select_one_as()
        .await?;
    assert_eq!(seo.and_then(|s| s.seo_title).as_deref(), Some("Hello from Yoast"));
    app.get("/hello/").await.assert_ok().assert_see("Hi.");
    // The autosave isn't a revision here, and one an earlier import brought in is gone.
    let revisions: Vec<(i64,)> = db::query!("SELECT id FROM entry_revisions ORDER BY id")
        .select_as()
        .await?;
    assert_eq!(revisions, [(30,)]);
    // Resized copies keep their names; REST's `full` is the original itself.
    let sizes: Option<Value> = db::query!("SELECT sizes FROM media WHERE id = 12").scalar().await?;
    assert_eq!(
        sizes,
        Some(
            json!({ "medium": { "file": "boiler-300x200.jpg", "width": 300, "height": 200, "mime_type": "image/jpeg" } })
        )
    );
    Ok(())
}

#[derive(db::FromRow)]
struct Status {
    status: String,
}

#[laravel::test(app = over_rest)]
async fn password_protected_posts_are_imported_as_private(app: Application) -> laravel::Result<()> {
    let _wordpress = wordpress(true);
    app.command("wp:import")
        .await
        .assert_successful()
        .assert_output_contains("11: Secret");

    let entry: Option<Status> = db::query!("SELECT status FROM entries WHERE id = 11")
        .select_one_as()
        .await?;
    assert_eq!(entry.map(|e| e.status).as_deref(), Some("private"));
    app.get("/secret/")
        .await
        .assert_not_found()
        .assert_dont_see("Only for clients.");
    Ok(())
}

#[laravel::test(app = over_rest)]
async fn without_the_plugin_users_keep_the_hash_they_already_have(app: Application) -> laravel::Result<()> {
    let _wordpress = wordpress(false);
    db::table("users")
        .insert(values! {
            id: 1, login: "ed", name: "Ed", email: "ed@acme.test", password: "",
            legacy_password: "$wp$2y$10$fromanearlierimport",
        })
        .await?;

    app.command("wp:import")
        .await
        .assert_successful()
        .assert_output_contains("The Laravel CMS Export plugin isn't active");

    let user = user().await?;
    assert_eq!(user.legacy_password.as_deref(), Some("$wp$2y$10$fromanearlierimport"));
    assert_eq!(user.role, "editor");
    Ok(())
}

#[laravel::test(app = over_rest)]
async fn sites_with_plain_permalinks_are_read_through_rest_route(app: Application) -> laravel::Result<()> {
    let _wordpress = wordpress_with(true, true);
    app.command("wp:import").await.assert_successful();

    assert_eq!(user().await?.legacy_password.as_deref(), Some("$wp$2y$10$exportedhash"));
    let seo: Option<Seo> = db::query!("SELECT seo_title FROM entries WHERE id = 10")
        .select_one_as()
        .await?;
    assert_eq!(seo.and_then(|s| s.seo_title).as_deref(), Some("Hello from Yoast"));
    Ok(())
}

#[derive(db::FromRow)]
struct StoredComment {
    id: i64,
    author_name: String,
}

#[laravel::test(app = over_rest)]
async fn comments_posted_before_cutover_survive_later_imports(app: Application) -> laravel::Result<()> {
    let _wordpress = wordpress(true);
    app.command("wp:import").await.assert_successful();

    // A visitor comments on the CMS while editors still work in WordPress.
    app.post("/-/comments")
        .form([
            ("comment_post_ID", "10"),
            ("author", "Cy"),
            ("email", "cy@example.test"),
            ("comment", "By Cy in the CMS."),
        ])
        .await
        .assert_ok();
    // Then WordPress takes its next comment, whose ID is 2, and the next import runs.
    SECOND_COMMENT.store(true, Ordering::SeqCst);
    app.command("wp:import").await.assert_successful();

    let comments: Vec<StoredComment> = db::query!("SELECT id, author_name FROM comments ORDER BY id")
        .select_as()
        .await?;
    let comments: Vec<(i64, &str)> = comments.iter().map(|c| (c.id, c.author_name.as_str())).collect();
    assert_eq!(comments, [(1, "Ana"), (2, "Ben"), (1_000_000_000, "Cy")]);
    Ok(())
}
