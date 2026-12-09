use laravel::db::{self, values};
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
