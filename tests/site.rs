use laravel::db::{self, values};
use laravel::http::client::{self, Request};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// A small imported site: a static front page, a page with a child, a draft, a
/// private page, and a page that uses a plugin's shortcode.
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
        (8, "private", Some("pricing"), None, "<p>Client pricing.</p>", None),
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
async fn non_ascii_urls_answer_however_their_escapes_are_cased(app: Application) -> laravel::Result<()> {
    seed().await?;
    // WordPress stores a non-ASCII slug percent-encoded, with lowercase escapes.
    db::table("entries")
        .insert(values! {
            id: 12, "type": "page", status: "publish", slug: "%e6%97%a5%e6%9c%ac", path: "%e6%97%a5%e6%9c%ac",
            title: "Japanese", content: "<p>Japanese.</p>", excerpt: "", fields: json!({}),
        })
        .await?;

    app.get("/%e6%97%a5%e6%9c%ac/")
        .await
        .assert_ok()
        .assert_see("Japanese.");
    app.get("/%E6%97%A5%E6%9C%AC/")
        .await
        .assert_status(301)
        .assert_redirect_to("/%e6%97%a5%e6%9c%ac/");
    Ok(())
}

#[laravel::test]
async fn id_urls_redirect_to_pretty_permalinks(app: Application) -> laravel::Result<()> {
    seed().await?;

    app.get("/?page_id=5")
        .await
        .assert_status(301)
        .assert_redirect_to("/about/");
    // `?p=` names any entry, pages included, and the rest of the query is kept.
    app.get("/?p=5&utm_source=news")
        .await
        .assert_status(301)
        .assert_redirect_to("/about/?utm_source=news");
    app.get("/?p=3").await.assert_status(404);
    app.get("/?p=abc").await.assert_ok().assert_see("Welcome.");
    Ok(())
}

#[laravel::test]
async fn plain_permalink_sites_answer_by_id(app: Application) -> laravel::Result<()> {
    seed().await?;
    db::table("settings")
        .filter(db::col("key").eq("permalink_structure"))
        .delete()
        .await?;
    for (id, kind, path, content) in [
        (20, "post", "?p=20", "<p>Plain post.</p>"),
        (21, "page", "?page_id=21", "<p>Plain page.</p>"),
    ] {
        db::table("entries")
            .insert(values! {
                id: id, "type": kind, status: "publish", slug: "plain", path: path,
                title: "Plain", content: content, excerpt: "", fields: json!({}),
            })
            .await?;
    }

    app.get("/?p=20").await.assert_ok().assert_see("Plain post.");
    app.get("/?p=20&utm_source=news")
        .await
        .assert_ok()
        .assert_see("Plain post.")
        .assert_header("cache-control", "public, max-age=0, s-maxage=86400");
    app.get("/?page_id=21").await.assert_ok().assert_see("Plain page.");
    // Asking for a post as a page, or a page as a post, redirects as WordPress does.
    app.get("/?page_id=20")
        .await
        .assert_status(301)
        .assert_redirect_to("/?p=20");
    app.get("/?p=21&utm_source=news")
        .await
        .assert_status(301)
        .assert_redirect_to("/?page_id=21&utm_source=news");
    Ok(())
}

#[laravel::test]
async fn yoast_title_templates_are_filled_with_the_sites_settings(app: Application) -> laravel::Result<()> {
    seed().await?;
    for (key, value) in [
        ("seo_separator", "sc-pipe"),
        ("seo_title_page", "%%title%% %%page%% %%sep%% %%sitename%%"),
    ] {
        db::table("settings")
            .insert(values! { key: key, value: Value::from(value) })
            .await?;
    }
    db::table("entries")
        .filter(db::col("id").eq(5))
        .update(values! { seo_title: "About us %%sep%% %%sitename%%", seo_description: "%%sitedesc%%" })
        .await?;

    app.get("/about/")
        .await
        .assert_see("<title>About us | Acme Plumbing</title>")
        .assert_dont_see("%%")
        .assert_dont_see(r#"name="description""#);
    app.get("/about/team/")
        .await
        .assert_see("<title>Entry 10 | Acme Plumbing</title>");
    Ok(())
}

#[laravel::test]
async fn archives_list_posts_as_wordpress_pages_them(app: Application) -> laravel::Result<()> {
    seed().await?;
    for (key, value) in [
        ("posts_per_page", "1"),
        ("timezone_string", "Pacific/Auckland"),
        ("permalink_structure", "/%year%/%postname%/"),
    ] {
        db::table("settings")
            .upsert(
                vec![values! { key: key, value: Value::from(value) }],
                ["key"],
                ["value"],
            )
            .await?;
    }
    for (id, taxonomy, slug, parent) in [
        (1, "category", "news", None),
        (2, "category", "local", Some(1)),
        (3, "category", "empty", None),
    ] {
        db::table("terms")
            .insert(values! { id: id, taxonomy: taxonomy, name: slug, slug: slug, description: "", parent_id: parent })
            .await?;
    }
    // New Year's Eve in UTC is already New Year's Day in Auckland.
    for (id, slug, at, term) in [
        (20, "older", "2025-12-31T16:00:00Z", 2),
        (21, "newer", "2026-03-01T00:00:00Z", 1),
    ] {
        let path = format!("2026/{slug}");
        db::table("entries")
            .insert(values! {
                id: id, "type": "post", status: "publish", slug: slug, path: path.as_str(), title: slug,
                content: "", excerpt: "", fields: json!({}), published_at: at.parse::<laravel::time::Timestamp>()?,
            })
            .await?;
        db::table("entry_terms")
            .insert(values! { entry_id: id, term_id: term })
            .await?;
    }
    app.command("pages:render").await.assert_successful();

    // A category lists its subcategories' posts, one page at a time.
    app.get("/category/news/")
        .await
        .assert_ok()
        .assert_see("/2026/newer/")
        .assert_dont_see("/2026/older/");
    app.get("/category/news/page/2/")
        .await
        .assert_ok()
        .assert_see("<title>news - Page 2 of 2 - Acme Plumbing</title>")
        .assert_see("/2026/older/");
    app.get("/category/news/page/3/").await.assert_status(404);
    app.get("/category/news/page/1/")
        .await
        .assert_status(301)
        .assert_redirect_to("/category/news/");
    app.get("/category/news/local/")
        .await
        .assert_ok()
        .assert_see("/2026/older/");
    app.get("/category/empty/").await.assert_status(404);
    app.get("/2026/01/01/").await.assert_ok().assert_see("/2026/older/");
    app.get("/2025/").await.assert_status(404);
    Ok(())
}

#[laravel::test]
async fn query_loop_pages_are_stored_and_served_as_their_own_pages(app: Application) -> laravel::Result<()> {
    seed().await?;
    for (id, slug, at) in [
        (20, "older", "2026-01-01T00:00:00Z"),
        (21, "newer", "2026-03-01T00:00:00Z"),
    ] {
        db::table("entries")
            .insert(values! {
                id: id, "type": "post", status: "publish", slug: slug, path: slug, title: slug,
                content: "", excerpt: "", fields: json!({}), published_at: at.parse::<laravel::time::Timestamp>()?,
            })
            .await?;
    }
    let content = r#"<!-- wp:query {"queryId":4,"query":{"perPage":1,"postType":"post"}} --><div class="wp-block-query"><!-- wp:post-template --><!-- wp:post-title {"isLink":true} /--><!-- /wp:post-template --></div><!-- /wp:query -->"#;
    db::table("entries")
        .filter(db::col("id").eq(5))
        .update(values! { content: content })
        .await?;
    app.command("pages:render").await.assert_successful();

    app.get("/about/")
        .await
        .assert_ok()
        .assert_see("/newer/")
        .assert_dont_see("/older/");
    app.get("/about/?query-4-page=2&utm_source=news")
        .await
        .assert_ok()
        .assert_see("/older/")
        .assert_dont_see("/newer/");
    app.get("/about/?query-4-page=3").await.assert_status(404);
    // A page without that loop ignores the parameter, as WordPress does.
    app.get("/contact/?query-4-page=2")
        .await
        .assert_ok()
        .assert_see("Write to us.");
    Ok(())
}

#[laravel::test]
async fn search_finds_published_entries_by_their_words(app: Application) -> laravel::Result<()> {
    seed().await?;
    db::table("settings")
        .upsert(
            vec![values! { key: "posts_per_page", value: Value::from("1") }],
            ["key"],
            ["value"],
        )
        .await?;
    db::table("entries")
        .filter(db::col("id").eq(10))
        .update(values! { content: "<p>Meet the plumbers on our team.</p>" })
        .await?;

    // Words match in any order, and the response sets no cookie, so the edge keeps it.
    let first = app.get("/?s=plumbers+family").await;
    first
        .assert_ok()
        .assert_header("cache-control", "public, max-age=0, s-maxage=300")
        .assert_header_missing("set-cookie")
        .assert_see("<title>You searched for plumbers family - Acme Plumbing</title>")
        .assert_see(r#"name="robots" content="noindex"#)
        .assert_see("/about/");
    app.get("/?s=plumbers")
        .await
        .assert_ok()
        .assert_see("2 results")
        .assert_see("/page/2/?s=plumbers");
    app.get("/page/2/?s=plumbers")
        .await
        .assert_ok()
        .assert_see("Page 2 of 2");
    app.get("/page/3/?s=plumbers").await.assert_status(404);
    app.get("/search/plumbers/").await.assert_ok().assert_see("2 results");
    // Drafts and private entries stay out of results.
    app.get("/?s=pricing")
        .await
        .assert_ok()
        .assert_see("0 results")
        .assert_dont_see("/pricing/");
    app.get("/?s=secret").await.assert_ok().assert_see("0 results");
    Ok(())
}

#[laravel::test]
async fn approved_comments_show_threaded_in_wordpress_paragraphs(app: Application) -> laravel::Result<()> {
    seed().await?;
    db::table("entries")
        .insert(values! {
            id: 20, "type": "post", status: "publish", slug: "news", path: "news", title: "News",
            content: "<p>News.</p>", excerpt: "", fields: json!({}),
        })
        .await?;
    for (id, parent, status, content) in [
        (
            1,
            None,
            "approved",
            "First line\nsecond line\n\nNew <b>paragraph</b><script>x</script>",
        ),
        (2, Some(1), "approved", "A reply"),
        (3, None, "pending", "Held for moderation"),
    ] {
        db::table("comments")
            .insert(values! {
                id: id, entry_id: 20, parent_id: parent, author_name: "Visitor", author_email: "", author_url: "",
                content: content, status: status,
            })
            .await?;
    }

    app.get("/news/")
        .await
        .assert_ok()
        .assert_see("<p>First line<br />\nsecond line</p>\n<p>New <b>paragraph</b></p>")
        .assert_dont_see("<script>")
        .assert_see(r#"<ol class="children"><li class="comment" id="comment-2">"#)
        .assert_dont_see("Held for moderation");
    Ok(())
}

#[laravel::test]
async fn drafts_and_unknown_paths_are_not_found(app: Application) -> laravel::Result<()> {
    seed().await?;

    app.get("/draft/").await.assert_status(404);
    app.get("/team/").await.assert_status(404).assert_see("Page not found");
    Ok(())
}

#[laravel::test]
async fn private_entries_open_only_through_an_unexpired_signed_link(app: Application) -> laravel::Result<()> {
    use laravel::time::ToSpan;
    seed().await?;
    let path = |url: String| {
        url.split_once("://")
            .and_then(|(_, rest)| rest.find('/').map(|i| rest[i..].to_owned()))
            .unwrap()
    };

    app.get("/pricing/")
        .await
        .assert_status(404)
        .assert_dont_see("Client pricing.");
    let link = path(laravel::url::temporary_signed_route(
        app::http::handlers::entries::shared,
        7.days(),
        8,
    )?);
    app.get(&link)
        .await
        .assert_ok()
        .assert_see("Client pricing.")
        .assert_see(r#"name="robots" content="noindex, nofollow""#)
        .assert_header("cache-control", "private, no-store")
        .assert_header_missing("set-cookie");

    app.get("/-/shared/8").await.assert_status(403);
    app.get(link.replace("/shared/8", "/shared/5")).await.assert_status(403);
    let expired = path(laravel::url::temporary_signed_route(
        app::http::handlers::entries::shared,
        laravel::time::Timestamp::UNIX_EPOCH,
        8,
    )?);
    app.get(&expired).await.assert_status(403);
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

#[laravel::test]
async fn public_pages_set_no_cookies_so_the_edge_can_cache_them(app: Application) -> laravel::Result<()> {
    seed().await?;

    for path in ["/", "/about/", "/nope/"] {
        app.get(path)
            .await
            .assert_header_missing("set-cookie")
            .assert_header("cache-control", "public, max-age=0, s-maxage=86400");
    }
    app.get("/about")
        .await
        .assert_status(301)
        .assert_header_missing("set-cookie");
    Ok(())
}

#[laravel::test]
async fn pages_are_served_as_rendered_until_their_content_changes(app: Application) -> laravel::Result<()> {
    seed().await?;
    app.command("pages:render")
        .await
        .assert_successful()
        .assert_error_output_contains("Rendered 5 pages: 5 changed, 0 removed");

    db::table("entries")
        .filter(db::col("id").eq(5))
        .update(values! { content: "<p>Plumbers since 1987.</p>" })
        .await?;
    app.get("/about/")
        .await
        .assert_see("Family plumbers.")
        .assert_dont_see("since 1987");

    app.command("pages:render")
        .await
        .assert_successful()
        .assert_error_output_contains("Rendered 5 pages: 1 changed, 0 removed")
        .assert_output_contains("changed /about/\n")
        .assert_output_missing("changed /about/team/");
    app.get("/about/").await.assert_see("Plumbers since 1987.");
    Ok(())
}

fn on_cloud() -> Application {
    app::testing::configure()
        .with_envs([
            ("CLOUD_API_TOKEN", "cloud-token"),
            ("CLOUD_ENVIRONMENT_ID", "env-1"),
            ("CLOUD_API_URL", "https://cloud.test/api"),
        ])
        .create()
}

#[laravel::test(app = on_cloud)]
async fn changed_pages_are_purged_from_the_edge_until_a_purge_succeeds(app: Application) -> laravel::Result<()> {
    seed().await?;
    // Laravel Cloud refuses the first purge, which is the front page's.
    let cloud = client::fake().with("cloud.test/*", client::sequence().push(500).when_empty(200));
    let purged = |field: &'static str, path: &'static str| {
        move |request: &Request| {
            request.url() == "https://cloud.test/api/environments/env-1/purge-edge-cache"
                && request.has_header("authorization", "Bearer cloud-token")
                && request.data()[field] == path
        }
    };

    app.command("pages:render").await.assert_successful();
    cloud.assert_sent_count(4);
    cloud.assert_sent(purged("path", "/"));
    // A prefix also clears the page's query-string copies.
    cloud.assert_sent(purged("prefix", "/about/"));

    // Nothing changed, so only the refused purge is sent again.
    app.command("pages:render").await.assert_successful();
    cloud.assert_sent_count(5);
    app.command("pages:render").await.assert_successful();
    cloud.assert_sent_count(5);

    // Cloud drops a repeat of the same purge within a minute while answering 200,
    // so a page changed again that soon waits for the minute to pass.
    db::table("entries")
        .filter(db::col("id").eq(5))
        .update(values! { title: "About us" })
        .await?;
    app.command("pages:render").await.assert_successful();
    cloud.assert_sent_count(5);
    app.command("pages:purge").await.assert_successful();
    cloud.assert_sent_count(5);
    app.travel(70.seconds());
    app.command("pages:purge").await.assert_successful();
    cloud.assert_sent_count(6);
    cloud.assert_sent(purged("prefix", "/about/"));
    // Sent once is enough.
    app.command("pages:purge").await.assert_successful();
    cloud.assert_sent_count(6);
    Ok(())
}

#[laravel::test]
async fn pages_style_the_palette_classes_content_uses(app: Application) -> laravel::Result<()> {
    seed().await?;
    // Without an imported palette, WordPress's default one.
    app.get("/about/")
        .await
        .assert_ok()
        .assert_see("--wp--preset--color--vivid-red: #cf2e2e;")
        .assert_see(".has-vivid-red-color{color: var(--wp--preset--color--vivid-red) !important;}");

    // The theme's palette replaces it, and a color that would break out of the stylesheet is left out.
    let palette = json!([
        { "slug": "accent", "name": "Accent", "color": "#d8613c" },
        { "slug": "base", "name": "Base", "color": "var(--wp--preset--color--white)" },
        { "slug": "evil", "name": "Evil", "color": "red}</style><script>alert(1)</script>" },
        { "slug": "bad slug", "name": "Bad", "color": "#000" },
    ]);
    db::table("settings")
        .insert(values! { key: "color_palette", value: palette })
        .await?;
    db::table("pages").delete().await?;
    app.get("/about/")
        .await
        .assert_ok()
        .assert_see("--wp--preset--color--accent: #d8613c;")
        .assert_see(".has-accent-background-color{background-color: var(--wp--preset--color--accent) !important;}")
        .assert_see("--wp--preset--color--base: var(--wp--preset--color--white);")
        .assert_dont_see("vivid-red")
        .assert_dont_see("evil")
        .assert_dont_see("bad slug");
    Ok(())
}
