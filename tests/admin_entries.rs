use app::models::User;
use laravel::db::{self, values};
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

const CONTENT: &str = "<!-- wp:paragraph -->\n<p>Hello.</p>\n<!-- /wp:paragraph -->";

async fn person(login: &str, role: &str) -> laravel::Result<User> {
    create!(User {
        login: login,
        name: login,
        email: format!("{login}@acme.test"),
        password: "password",
        role: role,
    })
    .await
}

/// A published post by `author`, a draft by someone else, and a page.
async fn seed(author: &User) -> laravel::Result<()> {
    for (key, value) in [
        ("blogname", "Acme"),
        ("permalink_structure", "/%postname%/"),
        ("home", "https://acme.test"),
    ] {
        db::table("settings")
            .insert(values! { key: key, value: Value::from(value) })
            .await?;
    }
    for (id, kind, status, path, title, author_id) in [
        (20, "post", "publish", Some("hello"), "Hello", author.id as i64),
        (21, "post", "draft", None, "Someone else's draft", 999),
        (22, "page", "publish", Some("about"), "About", 999),
    ] {
        db::table("entries")
            .insert(values! {
                id: id, "type": kind, status: status, slug: title.to_lowercase(), path: path, title: title,
                content: CONTENT, excerpt: "", author_id: author_id, fields: json!({}),
                published_at: Timestamp::now(), created_at: Timestamp::now(), updated_at: Timestamp::now(),
            })
            .await?;
    }
    Ok(())
}

#[laravel::test]
async fn editors_list_and_edit_posts_and_the_site_follows(app: Application) -> laravel::Result<()> {
    let editor = person("ed", "editor").await?;
    seed(&editor).await?;
    app.command("pages:render").await.assert_successful();

    app.get("/admin/entries?kind=post")
        .acting_as(&editor)
        .await
        .assert_inertia()
        .component("admin/Entries")
        .has_count("entries.data", 2)
        .equals("entries.data.0.url", Value::Null)
        .equals("entries.data.1.url", "/hello/")
        .equals("counts.publish", 1);
    app.get("/admin/entries?kind=post&search=else")
        .acting_as(&editor)
        .await
        .assert_inertia()
        .has_count("entries.data", 1);

    app.get("/admin/entries/20/edit")
        .acting_as(&editor)
        .await
        .assert_inertia()
        .component("admin/Edit")
        .equals("entry.content", CONTENT)
        .equals("locked", Value::Null);

    let edited = "<!-- wp:paragraph -->\n<p>Hello, edited.</p>\n<!-- /wp:paragraph -->";
    app.put("/admin/entries/20")
        .form([("title", "Hello again"), ("content", edited), ("status", "publish")])
        .acting_as(&editor)
        .await
        .assert_redirect();
    // The stored page was rendered again, and the edit kept a revision.
    app.get("/hello/")
        .await
        .assert_see("Hello again")
        .assert_see("Hello, edited.");
    let revisions: i64 = db::table("entry_revisions")
        .filter(db::col("entry_id").eq(20))
        .count()
        .await? as i64;
    assert_eq!(revisions, 1);

    // Unpublishing takes the page off the site.
    app.put("/admin/entries/20")
        .form([("title", "Hello again"), ("content", edited), ("status", "draft")])
        .acting_as(&editor)
        .await
        .assert_redirect();
    app.get("/hello/").await.assert_not_found();
    Ok(())
}

#[laravel::test]
async fn wordpress_roles_decide_who_edits_and_publishes(app: Application) -> laravel::Result<()> {
    let contributor = person("cy", "contributor").await?;
    seed(&contributor).await?;
    let subscriber = person("sub", "subscriber").await?;

    // Contributors edit their own entries, not others', and can't publish.
    app.get("/admin/entries/21/edit")
        .acting_as(&contributor)
        .await
        .assert_forbidden();
    db::table("entries")
        .filter(db::col("id").eq(20))
        .update(values! { status: "draft" })
        .await?;
    app.put("/admin/entries/20")
        .form([("title", "Mine"), ("content", CONTENT), ("status", "publish")])
        .acting_as(&contributor)
        .await
        .assert_invalid(&["status"]);
    app.put("/admin/entries/20")
        .form([("title", "Mine"), ("content", CONTENT), ("status", "pending")])
        .acting_as(&contributor)
        .await
        .assert_redirect();

    app.get("/admin/entries/20/edit")
        .acting_as(&subscriber)
        .await
        .assert_forbidden();
    app.get("/admin/entries/999/edit")
        .acting_as(&contributor)
        .await
        .assert_not_found();

    // The menu offers each role only the screens it may open: authors upload but don't
    // moderate or manage categories, and contributors do none of the three.
    let author = person("au", "author").await?;
    let editor = person("ed", "editor").await?;
    for (user, can) in [
        (&editor, [true, true, true]),
        (&author, [false, false, true]),
        (&contributor, [false, false, false]),
    ] {
        app.get("/admin/entries?kind=post")
            .acting_as(user)
            .await
            .assert_inertia()
            .equals("can.moderate_comments", can[0])
            .equals("can.manage_categories", can[1])
            .equals("can.upload_files", can[2]);
    }
    Ok(())
}

fn importing() -> Application {
    app::testing::configure()
        .with_envs([("WORDPRESS_DATABASE_URL", "mysql://wp:wp@127.0.0.1:1/wordpress")])
        .create()
}

#[laravel::test]
async fn authors_drafts_autosave_into_the_draft_itself(app: Application) -> laravel::Result<()> {
    let author = person("au", "author").await?;
    seed(&author).await?;
    db::table("entries")
        .filter(db::col("id").eq(20))
        .update(values! { status: "draft", path: None::<String> })
        .await?;

    app.get("/admin/entries/20/edit")
        .acting_as(&author)
        .await
        .assert_inertia()
        .equals("autosaves", "draft");
    let typed = "<!-- wp:paragraph -->\n<p>Half a thought &amp; more</p>\n<!-- /wp:paragraph -->";
    let response = app
        .post("/admin/entries/20/autosave")
        .json(json!({ "title": "Typing", "content": typed }))
        .acting_as(&author)
        .await;
    response.assert_successful();
    assert!(
        response.json()["updated"]
            .as_str()
            .is_some_and(|at| at.contains(" at "))
    );
    let saved: Option<(String, String, String)> =
        db::query!("SELECT title, content, status FROM entries WHERE id = 20")
            .select_one_as()
            .await?;
    assert_eq!(saved, Some(("Typing".into(), typed.into(), "draft".into())));
    // As in WordPress, a draft's autosave keeps no revision.
    let revisions = db::table("entry_revisions").count().await?;
    assert_eq!(revisions, 0);

    Ok(())
}

#[laravel::test]
async fn published_entries_autosave_into_a_separate_copy(app: Application) -> laravel::Result<()> {
    let editor = person("ed", "editor").await?;
    let other = person("jo", "editor").await?;
    seed(&editor).await?;
    app.command("pages:render").await.assert_successful();
    let typed = "<!-- wp:paragraph -->\n<p>Not ready yet.</p>\n<!-- /wp:paragraph -->";

    // A published page autosaves beside itself, so the site and the page stay as they were.
    app.get("/admin/entries/22/edit")
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("autosaves", "copy")
        .equals("autosave", Value::Null);
    let response = app
        .post("/admin/entries/22/autosave")
        .json(json!({ "title": "About us", "content": typed }))
        .acting_as(&editor)
        .await;
    response.assert_successful();
    assert_eq!(response.json()["into"], "copy");
    let live: Option<(String, String)> = db::query!("SELECT title, content FROM entries WHERE id = 22")
        .select_one_as()
        .await?;
    assert_eq!(live, Some(("About".into(), CONTENT.into())));
    app.get("/about/")
        .await
        .assert_see("About")
        .assert_dont_see("Not ready yet.");

    // Reopening offers it to its author only, as WordPress's autosave notice does.
    app.get("/admin/entries/22/edit")
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("autosave.title", "About us")
        .equals("autosave.content", typed);
    app.get("/admin/entries/22/edit")
        .acting_as(&other)
        .await
        .assert_inertia()
        .equals("autosave", Value::Null);

    // Typing back to what's saved drops it, and so does Save.
    app.post("/admin/entries/22/autosave")
        .json(json!({ "title": "About", "content": CONTENT }))
        .acting_as(&editor)
        .await
        .assert_successful();
    assert_eq!(db::table("entry_autosaves").count().await?, 0);
    for user in [&editor, &other] {
        app.post("/admin/entries/22/autosave")
            .json(json!({ "title": "About us", "content": typed }))
            .acting_as(user)
            .await
            .assert_successful();
    }
    app.put("/admin/entries/22")
        .form([("title", "About us"), ("content", typed), ("status", "publish")])
        .acting_as(&editor)
        .await
        .assert_redirect();
    let left: Vec<(i64,)> = db::query!("SELECT author_id FROM entry_autosaves").select_as().await?;
    assert_eq!(left, [(other.id as i64,)]);
    app.get("/about/").await.assert_see("Not ready yet.");
    Ok(())
}

#[laravel::test]
async fn editors_add_categories_from_the_edit_screen(app: Application) -> laravel::Result<()> {
    let editor = person("ed", "editor").await?;
    let author = person("au", "author").await?;
    seed(&author).await?;

    app.get("/admin/entries/20/edit")
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("can_add_categories", true);
    let added = app
        .post("/admin/categories")
        .json(json!({ "name": " Recipes " }))
        .acting_as(&editor)
        .await;
    added.assert_successful();
    let recipes = added.json()["id"].as_i64().expect("the new category's ID");
    assert_eq!(added.json()["name"], "Recipes");

    // The same name under the same parent is refused, in any case. A taken slug gets the
    // parent's slug, then a number; on a local WordPress 7.2 the same four came out the same.
    app.post("/admin/categories")
        .json(json!({ "name": "recipes" }))
        .acting_as(&editor)
        .await
        .assert_status(422);
    for category in [
        json!({ "name": "Recipes", "parent_id": recipes }),
        json!({ "name": "Soup" }),
        json!({ "name": "Soup!" }),
    ] {
        app.post("/admin/categories")
            .json(category)
            .acting_as(&editor)
            .await
            .assert_successful();
    }
    let slugs: Vec<(String, Option<i64>)> =
        db::query!("SELECT slug, parent_id FROM terms WHERE taxonomy = 'category' ORDER BY id")
            .select_as()
            .await?;
    let expected = [
        ("recipes", None),
        ("recipes-recipes", Some(recipes)),
        ("soup", None),
        ("soup-2", None),
    ];
    assert_eq!(slugs, expected.map(|(slug, parent)| (slug.to_owned(), parent)));
    app.post("/admin/categories")
        .json(json!({ "name": "Orphan", "parent_id": 9999 }))
        .acting_as(&editor)
        .await
        .assert_status(422);

    // Authors can't manage categories, as in WordPress.
    app.get("/admin/entries/20/edit")
        .acting_as(&author)
        .await
        .assert_inertia()
        .equals("can_add_categories", false);
    app.post("/admin/categories")
        .json(json!({ "name": "Mine" }))
        .acting_as(&author)
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn editors_manage_and_delete_categories(app: Application) -> laravel::Result<()> {
    let editor = person("ed", "editor").await?;
    let author = person("au", "author").await?;
    seed(&author).await?;
    // Uncategorized (the default), News with Local under it, and Local's own child.
    for (id, name, slug, parent) in [
        (900_000_101, "Uncategorized", "uncategorized", None),
        (900_000_102, "News", "news", None),
        (900_000_103, "Local", "local", Some(900_000_102)),
        (900_000_104, "Weather", "weather", Some(900_000_103)),
    ] {
        db::table("terms")
            .insert(
                values! { id: id, taxonomy: "category", name: name, slug: slug, description: "", parent_id: parent },
            )
            .await?;
    }
    db::table("settings")
        .insert(values! { key: "default_category", value: Value::from("900000101") })
        .await?;
    // The published post is only in Local; the draft is in Local and News.
    for (entry, term) in [(20, 900_000_103), (21, 900_000_103), (21, 900_000_102)] {
        db::table("entry_terms")
            .insert(values! { entry_id: entry, term_id: term, position: 0 })
            .await?;
    }
    db::table("menus")
        .insert(values! { id: 1, name: "Main", slug: "main" })
        .await?;
    for (id, parent, kind, target) in [(1, None, "term", Some(900_000_103)), (2, Some(1), "custom", None)] {
        db::table("menu_items")
            .insert(values! { id: id, menu_id: 1, parent_id: parent, kind: kind, target_id: target, url: "/x/" })
            .await?;
    }
    app.command("pages:render").await.assert_successful();
    app.get("/category/news/local/").await.assert_ok();

    // Counts are published posts directly in a category, as WordPress counts them.
    app.get("/admin/categories")
        .acting_as(&editor)
        .await
        .assert_inertia()
        .component("admin/Categories")
        .has_count("categories", 4)
        .equals("categories.0.name", "Local")
        .equals("categories.0.count", 1)
        .equals("categories.1.count", 0)
        .equals("default_category", 900_000_101)
        .equals("urls.900000103", "/category/news/local/");

    // A typed slug another category has is refused; an empty one is made from the name.
    app.put("/admin/categories/900000104")
        .form([("name", "Weather"), ("slug", "news"), ("parent_id", "900000103")])
        .acting_as(&editor)
        .await
        .assert_invalid(&["slug"]);
    app.put("/admin/categories/900000104")
        .form([
            ("name", "News"),
            ("slug", ""),
            ("parent_id", "900000103"),
            ("description", "Rain."),
        ])
        .acting_as(&editor)
        .await
        .assert_redirect();
    let renamed: Option<(String, String)> = db::query!("SELECT name, slug FROM terms WHERE id = 900000104")
        .select_one_as()
        .await?;
    assert_eq!(renamed, Some(("News".into(), "news-local".into())));
    // A category can't go under itself or anything under it.
    app.put("/admin/categories/900000102")
        .form([("name", "News"), ("slug", "news"), ("parent_id", "900000104")])
        .acting_as(&editor)
        .await
        .assert_invalid(&["parent_id"]);

    // Deleting Local moves its child up to News, puts the post that was only in Local in the
    // default, and takes its menu item off the menu, its child moving up.
    app.delete("/admin/categories/900000103")
        .acting_as(&editor)
        .await
        .assert_redirect_to("/admin/categories");
    let parent: Option<Option<i64>> = db::query!("SELECT parent_id FROM terms WHERE id = 900000104")
        .scalar()
        .await?;
    assert_eq!(parent, Some(Some(900_000_102)));
    let placed: Vec<(i64, i64)> = db::query!("SELECT entry_id, term_id FROM entry_terms ORDER BY entry_id, term_id")
        .select_as()
        .await?;
    assert_eq!(placed, [(20, 900_000_101), (21, 900_000_102)]);
    let items: Vec<(i64, Option<i64>)> = db::query!("SELECT id, parent_id FROM menu_items ORDER BY id")
        .select_as()
        .await?;
    assert_eq!(items, [(2, None)]);
    app.get("/category/news/local/").await.assert_not_found();
    app.get("/category/uncategorized/")
        .await
        .assert_ok()
        .assert_see("Hello");

    // The default category stays, and authors can't manage categories.
    app.delete("/admin/categories/900000101")
        .acting_as(&editor)
        .await
        .assert_invalid(&["category"]);
    app.get("/admin/categories").acting_as(&author).await.assert_forbidden();
    app.delete("/admin/categories/900000102")
        .acting_as(&author)
        .await
        .assert_forbidden();
    let left = db::table("terms")
        .filter(db::col("taxonomy").eq("category"))
        .count()
        .await?;
    assert_eq!(left, 3);
    Ok(())
}

#[laravel::test]
async fn posts_follow_their_category_to_its_new_url(app: Application) -> laravel::Result<()> {
    let editor = person("ed", "editor").await?;
    seed(&editor).await?;
    db::table("settings")
        .filter(db::col("key").eq("permalink_structure"))
        .update(values! { value: Value::from("/blog/%category%/%postname%/") })
        .await?;
    for (id, name, slug, parent) in [
        (900_000_201, "News", "news", None),
        (900_000_202, "Local", "local", Some(900_000_201)),
        (900_000_203, "Guides", "guides", None),
        (900_000_204, "Uncategorized", "uncategorized", None),
    ] {
        db::table("terms")
            .insert(
                values! { id: id, taxonomy: "category", name: name, slug: slug, description: "", parent_id: parent },
            )
            .await?;
    }
    db::table("settings")
        .insert(values! { key: "default_category", value: Value::from("900000204") })
        .await?;
    // Post 20's URL uses Guides, though Local is its lowest category, as a Yoast primary
    // category makes it; post 23 is only in Local.
    db::table("entries")
        .filter(db::col("id").eq(20))
        .update(values! { path: "blog/guides/hello" })
        .await?;
    db::table("entries")
        .insert(values! {
            id: 23, "type": "post", status: "publish", slug: "second", path: "blog/news/local/second",
            title: "Second", content: CONTENT, excerpt: "", author_id: editor.id as i64, fields: json!({}),
            published_at: Timestamp::now(), created_at: Timestamp::now(), updated_at: Timestamp::now(),
        })
        .await?;
    for (entry, term) in [(20, 900_000_202), (20, 900_000_203), (23, 900_000_202)] {
        db::table("entry_terms")
            .insert(values! { entry_id: entry, term_id: term, position: 0 })
            .await?;
    }
    app.command("pages:render").await.assert_successful();
    let path = |id: i64| async move {
        let path: Option<String> = db::query!("SELECT path FROM entries WHERE id = {id}").scalar().await?;
        laravel::Result::<Option<String>>::Ok(path)
    };
    let rename = |slug: &'static str| {
        app.put("/admin/categories/900000201")
            .form([("name", "News"), ("slug", slug)])
            .acting_as(&editor)
    };

    // Renaming a parent moves its subcategory's posts, and the old URL sends them on.
    rename("headlines").await.assert_redirect();
    assert_eq!(path(23).await?.as_deref(), Some("blog/headlines/local/second"));
    assert_eq!(path(20).await?.as_deref(), Some("blog/guides/hello"));
    app.get("/blog/headlines/local/second/")
        .await
        .assert_ok()
        .assert_see("Second");
    app.get("/blog/news/local/second/")
        .await
        .assert_status(301)
        .assert_redirect_to("/blog/headlines/local/second/");

    // Deleting the category a URL uses moves the post to the one it has left.
    app.delete("/admin/categories/900000203")
        .acting_as(&editor)
        .await
        .assert_redirect();
    assert_eq!(path(20).await?.as_deref(), Some("blog/headlines/local/hello"));
    app.get("/blog/guides/hello/")
        .await
        .assert_redirect_to("/blog/headlines/local/hello/");

    // Renaming it back gives the first URL back, and both old ones lead to the live one.
    rename("news").await.assert_redirect();
    app.get("/blog/news/local/second/")
        .await
        .assert_ok()
        .assert_see("Second");
    app.get("/blog/headlines/local/second/")
        .await
        .assert_redirect_to("/blog/news/local/second/");
    app.get("/blog/guides/hello/")
        .await
        .assert_redirect_to("/blog/news/local/hello/");

    // Saving a post keeps its URL while it stays in the category the URL uses, even beside a
    // lower one, and moves it when it leaves that category.
    let save = |categories: &[&'static str]| {
        let mut form = vec![("title", "Second"), ("content", CONTENT), ("status", "publish")];
        let keys = ["categories[0]", "categories[1]"];
        form.extend(keys.iter().copied().zip(categories.iter().copied()));
        app.put("/admin/entries/23").form(form).acting_as(&editor)
    };
    save(&["900000202", "900000201"]).await.assert_redirect();
    assert_eq!(path(23).await?.as_deref(), Some("blog/news/local/second"));
    save(&["900000204"]).await.assert_redirect();
    assert_eq!(path(23).await?.as_deref(), Some("blog/uncategorized/second"));
    app.get("/blog/uncategorized/second/")
        .await
        .assert_ok()
        .assert_see("Second");
    app.get("/blog/news/local/second/")
        .await
        .assert_redirect_to("/blog/uncategorized/second/");
    app.get("/blog/headlines/local/second/")
        .await
        .assert_redirect_to("/blog/uncategorized/second/");

    // Moving back gives the old URL back, and the one it left now sends visitors there.
    save(&["900000202"]).await.assert_redirect();
    app.get("/blog/news/local/second/")
        .await
        .assert_ok()
        .assert_see("Second");
    app.get("/blog/uncategorized/second/")
        .await
        .assert_redirect_to("/blog/news/local/second/");
    Ok(())
}

#[laravel::test(app = importing)]
async fn edits_wait_until_wordpress_stops_being_imported(app: Application) -> laravel::Result<()> {
    let editor = person("ed", "editor").await?;
    seed(&editor).await?;

    app.get("/admin/entries/20/edit")
        .acting_as(&editor)
        .await
        .assert_inertia()
        .satisfies("locked", |reason: String| {
            reason.contains("WordPress is still imported")
        });
    app.put("/admin/entries/20")
        .form([("title", "Lost"), ("content", CONTENT), ("status", "publish")])
        .acting_as(&editor)
        .await
        .assert_invalid(&["status"]);
    app.post("/admin/entries/20/autosave")
        .json(json!({ "title": "Lost", "content": CONTENT }))
        .acting_as(&editor)
        .await
        .assert_status(409);
    let title: Option<String> = db::query!("SELECT title FROM entries WHERE id = 20").scalar().await?;
    assert_eq!(title.as_deref(), Some("Hello"));
    assert_eq!(db::table("entry_autosaves").count().await?, 0);
    Ok(())
}

#[derive(db::FromRow)]
struct Linked {
    taxonomy: String,
    slug: String,
}

#[laravel::test]
async fn editors_set_a_posts_categories_tags_and_seo(app: Application) -> laravel::Result<()> {
    let editor = person("ed", "editor").await?;
    seed(&editor).await?;
    // IDs well past the terms sequence, which other tests advance and rollbacks
    // don't rewind, so the new tag below can't be given one of them.
    for (id, taxonomy, name, slug) in [
        (900_000_007, "category", "News", "news"),
        (900_000_008, "category", "Updates", "updates"),
        (900_000_009, "post_tag", "Old", "old"),
        (900_000_010, "post_format", "Aside", "post-format-aside"),
    ] {
        db::table("terms")
            .insert(values! { id: id, taxonomy: taxonomy, name: name, slug: slug, description: "" })
            .await?;
    }
    for term in [900_000_007, 900_000_009, 900_000_010] {
        db::table("entry_terms")
            .insert(values! { entry_id: 20, term_id: term, position: 0 })
            .await?;
    }

    app.get("/admin/entries/20/edit")
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("entry.categories", json!([900_000_007]))
        .equals("entry.tags", json!(["Old"]))
        .has_count("categories", 2);

    // Move it to Updates, keep Old, add a new tag, and give it its own SEO title.
    // A tag's ID passed as a category is ignored.
    app.put("/admin/entries/20")
        .form([
            ("title", "Hello"),
            ("content", CONTENT),
            ("status", "publish"),
            ("categories[0]", "900000008"),
            ("categories[1]", "900000009"),
            ("tags[0]", "old"),
            ("tags[1]", "Fresh Ideas"),
            ("seo_title", "Custom %%sep%% %%sitename%%"),
            ("seo_description", "All about hello."),
            ("seo_noindex", "on"),
        ])
        .acting_as(&editor)
        .await
        .assert_redirect();

    let linked: Vec<Linked> = db::query!(
        "SELECT t.taxonomy, t.slug FROM entry_terms et JOIN terms t ON t.id = et.term_id
         WHERE et.entry_id = 20 ORDER BY t.taxonomy, et.position"
    )
    .select_as()
    .await?;
    let linked: Vec<(&str, &str)> = linked.iter().map(|l| (l.taxonomy.as_str(), l.slug.as_str())).collect();
    assert_eq!(
        linked,
        [
            ("category", "updates"),
            ("post_format", "post-format-aside"),
            ("post_tag", "old"),
            ("post_tag", "fresh-ideas")
        ]
    );

    app.get("/hello/")
        .await
        .assert_see("<title>Custom - Acme</title>")
        .assert_see(r#"<meta name="description" content="All about hello."/>"#)
        .assert_see(r#"<meta name="robots" content="noindex, nofollow"/>"#);
    app.get("/category/updates/").await.assert_ok().assert_see("Hello");
    app.get("/category/news/").await.assert_not_found();

    // Saved with no category, it gets the site's default, as in WordPress's classic editor,
    // and keeps its tags and format.
    db::table("settings")
        .insert(values! { key: "default_category", value: Value::from("900000007") })
        .await?;
    app.put("/admin/entries/20")
        .form([
            ("title", "Hello"),
            ("content", CONTENT),
            ("status", "publish"),
            ("tags[0]", "old"),
        ])
        .acting_as(&editor)
        .await
        .assert_redirect();
    let linked: Vec<Linked> = db::query!(
        "SELECT t.taxonomy, t.slug FROM entry_terms et JOIN terms t ON t.id = et.term_id
         WHERE et.entry_id = 20 ORDER BY t.taxonomy, et.position"
    )
    .select_as()
    .await?;
    let linked: Vec<(&str, &str)> = linked.iter().map(|l| (l.taxonomy.as_str(), l.slug.as_str())).collect();
    assert_eq!(
        linked,
        [
            ("category", "news"),
            ("post_format", "post-format-aside"),
            ("post_tag", "old")
        ]
    );
    app.get("/category/news/").await.assert_ok().assert_see("Hello");

    // A canonical URL must be a URL.
    app.put("/admin/entries/20")
        .form([
            ("title", "Hello"),
            ("content", CONTENT),
            ("status", "publish"),
            ("seo_canonical", "not a url"),
        ])
        .acting_as(&editor)
        .await
        .assert_invalid(&["seo_canonical"]);
    Ok(())
}

#[derive(db::FromRow)]
struct Stored {
    id: i64,
    file: String,
    mime_type: String,
    width: Option<i64>,
    height: Option<i64>,
    entry_id: Option<i64>,
}

#[laravel::test]
async fn editors_upload_media_and_set_featured_images(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;
    let editor = person("ed", "editor").await?;
    let contributor = person("cy", "contributor").await?;
    seed(&editor).await?;

    // A file already named like the first upload's 300x225 copy, so the second
    // `boiler-room-1` takes the next name.
    let folder = Timestamp::now().strftime("%Y/%m").to_string();
    disk.put(&format!("{folder}/boiler-room-1-300x225.png"), "someone else's")
        .await?;

    // Three uploads with the same name from post 20's edit screen.
    for _ in 0..3 {
        app.post("/admin/media")
            .attach("file", Attachment::fake_image("Boiler Room.png", 640, 480))
            .form([("entry_id", "20")])
            .acting_as(&editor)
            .await
            .assert_redirect();
    }
    let stored: Vec<Stored> = db::query!("SELECT id, file, mime_type, width, height, entry_id FROM media ORDER BY id")
        .select_as()
        .await?;
    assert_eq!(stored.len(), 3);
    assert_eq!(stored[0].file, format!("{folder}/boiler-room.png"));
    assert_eq!(stored[1].file, format!("{folder}/boiler-room-2.png"));
    assert_eq!(stored[2].file, format!("{folder}/boiler-room-3.png"));
    assert_eq!(
        (
            stored[0].mime_type.as_str(),
            stored[0].width,
            stored[0].height,
            stored[0].entry_id
        ),
        ("image/png", Some(640), Some(480), Some(20))
    );
    disk.assert_exists(&stored[1].file).await;

    // Each gets WordPress's copies under the default Media settings: a 300x225
    // medium and a cropped 150x150 thumbnail, and nothing enlarged.
    let first = stored[0].id;
    let sizes: Option<Value> = db::query!("SELECT sizes FROM media WHERE id = {first}")
        .scalar()
        .await?;
    assert_eq!(
        sizes,
        Some(json!({
            "medium": { "file": "boiler-room-300x225.png", "width": 300, "height": 225, "mime_type": "image/png" },
            "thumbnail": { "file": "boiler-room-150x150.png", "width": 150, "height": 150, "mime_type": "image/png" },
        }))
    );
    for copy in [
        "boiler-room-300x225.png",
        "boiler-room-150x150.png",
        "boiler-room-2-300x225.png",
    ] {
        disk.assert_exists(&format!("{folder}/{copy}")).await;
    }
    disk.assert_contents(&format!("{folder}/boiler-room-1-300x225.png"), "someone else's")
        .await;

    // Only real images, video, audio and PDFs, and not from contributors.
    app.post("/admin/media")
        .attach("file", Attachment::from_data("<svg onload=alert(1)></svg>", "logo.svg"))
        .acting_as(&editor)
        .await
        .assert_invalid(&["file"]);
    app.post("/admin/media")
        .attach("file", Attachment::fake_image("mine.png", 10, 10))
        .acting_as(&contributor)
        .await
        .assert_forbidden();

    // The featured image shows on the post, with its alternative text.
    let image = stored[0].id.to_string();
    app.put("/admin/entries/20")
        .form([
            ("title", "Hello"),
            ("content", CONTENT),
            ("status", "publish"),
            ("featured_media_id", &image),
        ])
        .acting_as(&editor)
        .await
        .assert_redirect();
    app.put(format!("/admin/media/{image}"))
        .form([("title", "Boiler"), ("alt", "The boiler room")])
        .acting_as(&editor)
        .await
        .assert_redirect();
    let page = app.get("/hello/").await.assert_ok().text();
    assert!(page.contains(r#"alt="The boiler room""#), "{page}");
    // The browser may load the medium copy, the square thumbnail being another shape.
    assert!(
        page.contains(&format!("/{folder}/boiler-room.png 640w, "))
            && page.contains(&format!("/{folder}/boiler-room-300x225.png 300w\"")),
        "{page}"
    );
    assert!(page.contains(r#"sizes="(max-width: 720px) 100vw, 720px""#), "{page}");
    app.get("/admin/entries/20/edit")
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("entry.featured.id", json!(stored[0].id));

    // Deleting it removes the file and takes it off the post.
    app.delete(format!("/admin/media/{image}"))
        .acting_as(&editor)
        .await
        .assert_redirect();
    disk.assert_missing(&stored[0].file).await;
    disk.assert_missing(&format!("{folder}/boiler-room-300x225.png")).await;
    disk.assert_missing(&format!("{folder}/boiler-room-150x150.png")).await;
    let featured: Option<Option<i64>> = db::query!("SELECT featured_media_id FROM entries WHERE id = 20")
        .scalar()
        .await?;
    assert_eq!(featured, Some(None));
    app.get("/hello/").await.assert_ok().assert_dont_see("boiler-room.png");

    // A featured image must be an image in the library.
    app.put("/admin/entries/20")
        .form([
            ("title", "Hello"),
            ("content", CONTENT),
            ("status", "publish"),
            ("featured_media_id", "999"),
        ])
        .acting_as(&editor)
        .await
        .assert_invalid(&["featured_media_id"]);
    Ok(())
}

#[laravel::test(app = importing)]
async fn uploads_wait_until_wordpress_stops_being_imported(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    let editor = person("ed", "editor").await?;
    app.post("/admin/media")
        .attach("file", Attachment::fake_image("early.png", 10, 10))
        .acting_as(&editor)
        .await
        .assert_invalid(&["file"]);
    let count: Option<i64> = db::query!("SELECT COUNT(*) FROM media").scalar().await?;
    assert_eq!(count, Some(0));
    Ok(())
}

async fn library(files: &[(&str, Value)]) -> laravel::Result<()> {
    for (file, sizes) in files {
        db::table("media")
            .insert(values! {
                slug: "file", title: "File", file: *file, mime_type: "image/jpeg", alt: "", caption: "",
                description: "", sizes: sizes.clone(),
            })
            .await?;
    }
    Ok(())
}

#[laravel::test]
async fn old_upload_links_go_to_the_media_disk_after_cutover(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;
    seed(&person("ed", "editor").await?).await?;
    let sizes = json!({
        "large": { "file": "boiler-1024x683.jpg" },
        "medium": { "file": "boiler-300x200.jpg" },
    });
    library(&[
        ("2026/12/handout.pdf", json!({})),
        ("2026/12/boiler-scaled.jpg", sizes),
        ("2026/12/boiler.png", json!({})),
    ])
    .await?;
    for file in [
        "2026/12/plugin.css",
        "2026/12/boiler-1024x683.jpg",
        "2026/12/boiler-640x480.jpg",
    ] {
        disk.put(file, "copied").await?;
    }

    // A resized copy WordPress listed and that was copied is served itself.
    // Others go to the original, the `-scaled` one for a big image, as does the
    // big image's own name, and the other extension's file doesn't count.
    for (link, file) in [
        ("2026/12/handout.pdf", "2026/12/handout.pdf"),
        ("2026/12/boiler-1024x683.jpg", "2026/12/boiler-1024x683.jpg"),
        ("2026/12/boiler-300x200.jpg", "2026/12/boiler-scaled.jpg"),
        ("2026/12/boiler-640x480.jpg", "2026/12/boiler-scaled.jpg"),
        ("2026/12/boiler.jpg", "2026/12/boiler-scaled.jpg"),
        ("2026/12/plugin.css", "2026/12/plugin.css"),
    ] {
        let response = app.get(format!("/wp-content/uploads/{link}")).await;
        response.assert_status(301);
        let location = response.header("location").unwrap_or_default().to_owned();
        assert!(
            location.ends_with(&format!("/{file}")) && !location.contains("wp-content"),
            "{link}: {location}"
        );
    }
    for missing in ["2026/12/gone.jpg", "2026/12/../../.env", "2026/12/handout-10x10.gif"] {
        app.get(format!("/wp-content/uploads/{missing}"))
            .await
            .assert_not_found();
    }
    Ok(())
}

#[laravel::test(app = importing)]
async fn old_upload_links_go_to_wordpress_until_cutover(app: Application) -> laravel::Result<()> {
    seed(&person("ed", "editor").await?).await?;
    app.get("/wp-content/uploads/2026/12/boiler-1024x683.jpg")
        .await
        .assert_redirect_to("https://acme.test/wp-content/uploads/2026/12/boiler-1024x683.jpg");
    Ok(())
}
