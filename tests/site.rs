use laravel::db::{self, values};
use laravel::http::client::{self, Request};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// A small imported site: a static front page, a page with a child, a draft, and
/// a page that uses a plugin's shortcode.
async fn seed() -> laravel::Result<()> {
    for (key, value) in [
        ("blogname", "Acme Plumbing"),
        ("show_on_front", "page"),
        ("page_on_front", "7"),
        ("permalink_structure", "/%postname%/"),
        ("home", "https://acme.test"),
    ] {
        db::table("settings")
            .insert(values! { key: key, value: Value::from(value) })
            .await?;
    }
    for (id, status, path, parent, content, seo_title) in [
        (
            7,
            "publish",
            Some("home"),
            None,
            "<!-- wp:paragraph --><p>Welcome.</p><!-- /wp:paragraph -->",
            None,
        ),
        (
            5,
            "publish",
            Some("about"),
            None,
            "<p>Family plumbers.</p>",
            Some("About Acme, Zurich plumbers"),
        ),
        (
            10,
            "publish",
            Some("about/team"),
            Some(5),
            "<p>Meet the team.</p>",
            None,
        ),
        (
            6,
            "publish",
            Some("contact"),
            None,
            "<p>Write to us.</p>[contact-form-7 id=\"4\"]",
            None,
        ),
        (3, "draft", None, None, "<p>Secret.</p>", None),
    ] {
        let title = format!("Entry {id}");
        db::table("entries")
            .insert(values! {
                id: id, "type": "page", status: status, slug: path.unwrap_or("draft"), path: path,
                title: title.as_str(), content: content, excerpt: "", parent_id: parent,
                seo_title: seo_title, fields: json!({}),
            })
            .await?;
    }
    db::table("redirects")
        .insert(values! { source: "/about-us", target: "/about/", status_code: 301 })
        .await?;
    Ok(())
}

#[laravel::test]
async fn pages_answer_on_their_wordpress_urls(app: Application) -> laravel::Result<()> {
    seed().await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see("Welcome.")
        .assert_dont_see("<!-- wp:");
    app.get("/about/")
        .await
        .assert_ok()
        .assert_see("<title>About Acme, Zurich plumbers</title>");
    app.get("/about/team/")
        .await
        .assert_ok()
        .assert_see("<title>Entry 10 - Acme Plumbing</title>");
    app.get("/about").await.assert_status(301).assert_redirect_to("/about/");
    app.get("/home/").await.assert_status(301).assert_redirect_to("/");
    app.get("/About-Us")
        .await
        .assert_status(301)
        .assert_redirect_to("/about/");
    Ok(())
}

#[laravel::test]
async fn drafts_and_unknown_paths_are_not_found(app: Application) -> laravel::Result<()> {
    seed().await?;

    app.get("/draft/").await.assert_status(404);
    app.get("/team/").await.assert_status(404);
    Ok(())
}

#[laravel::test]
async fn pages_name_the_shortcodes_they_cannot_render(app: Application) -> laravel::Result<()> {
    seed().await?;

    app.get("/contact/")
        .await
        .assert_ok()
        .assert_header("x-cms-unrendered", "shortcode contact-form-7")
        .assert_see("Write to us.")
        .assert_dont_see("[contact-form-7 id");
    Ok(())
}

fn behind_wordpress() -> Application {
    app::testing::configure()
        .with_env("WORDPRESS_URL", "http://wordpress.test")
        .create()
}

/// A WordPress that answers with what it was asked for.
fn wordpress() -> client::HttpFake {
    client::fake().with("wordpress.test/*", |request: &Request| {
        client::response().header("x-wordpress", "yes").body(format!(
            "wordpress {} {}",
            request.method(),
            request.url()
        ))
    })
}

#[laravel::test(app = behind_wordpress)]
async fn the_cms_answers_the_pages_it_can_render_fully(app: Application) -> laravel::Result<()> {
    seed().await?;
    let wordpress = wordpress();

    app.get("/about/")
        .await
        .assert_ok()
        .assert_header("x-served-by", "cms")
        .assert_see("Family plumbers.");
    app.get("/about/?utm_source=news")
        .await
        .assert_header("x-served-by", "cms");
    app.get("/about-us")
        .await
        .assert_status(301)
        .assert_redirect_to("/about/");
    wordpress.assert_nothing_sent();
    Ok(())
}

#[laravel::test(app = behind_wordpress)]
async fn wordpress_answers_everything_else_on_the_url_the_visitor_sent(app: Application) -> laravel::Result<()> {
    seed().await?;
    let _wordpress = wordpress();

    // Pages the CMS flags or doesn't have, with WordPress's trailing slash kept.
    app.get("/contact/")
        .await
        .assert_ok()
        .assert_header("x-served-by", "wordpress")
        .assert_see("wordpress GET http://wordpress.test/contact/");
    app.get("/draft/")
        .await
        .assert_see("wordpress GET http://wordpress.test/draft/");
    app.get("/category/news/")
        .await
        .assert_see("wordpress GET http://wordpress.test/category/news/");
    // WordPress's own paths and queries never reach the CMS.
    app.get("/?s=boiler")
        .await
        .assert_see("wordpress GET http://wordpress.test/?s=boiler");
    app.get("/wp-admin/")
        .await
        .assert_see("wordpress GET http://wordpress.test/wp-admin/");
    Ok(())
}

#[laravel::test(app = behind_wordpress)]
async fn form_posts_reach_wordpress_with_their_body_and_the_visitors_host_forwarded(
    app: Application,
) -> laravel::Result<()> {
    seed().await?;
    let wordpress = client::fake().with(
        "wordpress.test/*",
        client::response()
            .status(302)
            .header("location", "https://acme.test/wp-admin/"),
    );

    app.post("/wp-login.php")
        .header("host", "acme.test")
        .form(json!({ "log": "ed", "pwd": "secret" }))
        .await
        .assert_status(302)
        .assert_redirect_to("https://acme.test/wp-admin/");
    wordpress.assert_sent(|request| {
        request.method() == "POST"
            && request.has_header("x-forwarded-host", "acme.test")
            && String::from_utf8_lossy(request.body()).contains("log=ed")
    });
    Ok(())
}
