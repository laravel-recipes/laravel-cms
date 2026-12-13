use app::mail::CommentNotice;
use app::models::User;
use laravel::db::{self, values};
use laravel::mail;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

/// A post that takes comments, one that doesn't, and the post's author. `settings`
/// are WordPress discussion settings on top of the defaults.
async fn seed(settings: &[(&str, &str)]) -> laravel::Result<User> {
    let defaults = [
        ("blogname", "Acme Plumbing"),
        ("permalink_structure", "/%postname%/"),
        ("home", "https://acme.test"),
        ("admin_email", "admin@acme.test"),
    ];
    for (key, value) in defaults.iter().chain(settings) {
        db::table("settings")
            .insert(values! { key: *key, value: Value::from(*value) })
            .await?;
    }
    let author = create!(User {
        login: "ed",
        name: "Ed",
        email: "ed@acme.test",
        password: "password",
        role: "editor",
    })
    .await?;
    for (id, slug, comments) in [(20, "open", "open"), (21, "closed", "closed")] {
        db::table("entries")
            .insert(values! {
                id: id, "type": "post", status: "publish", slug: slug, path: slug, title: format!("The {slug} post"),
                content: "<p>Hello.</p>", excerpt: "", author_id: author.id as i64,
                fields: json!({ "comment_status": comments }), published_at: Timestamp::now(),
            })
            .await?;
    }
    Ok(author)
}

fn comment<'a>(name: &'a str, text: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![
        ("comment_post_ID", "20"),
        ("comment_parent", "0"),
        ("author", name),
        ("email", "ana@example.test"),
        ("url", ""),
        ("comment", text),
        ("trap", ""),
    ]
}

#[derive(db::FromRow)]
struct Stored {
    id: i64,
    status: String,
}

async fn stored() -> laravel::Result<Vec<Stored>> {
    db::query!("SELECT id, status FROM comments ORDER BY id")
        .select_as()
        .await
}

#[laravel::test]
async fn a_first_comment_waits_and_a_returning_commenter_shows_at_once(app: Application) -> laravel::Result<()> {
    seed(&[]).await?;
    let mail = mail::fake();

    app.get("/open/")
        .await
        .assert_ok()
        .assert_see(r#"<form action="/-/comments" method="post""#)
        .assert_see(r#"name="comment_post_ID" value="20""#);
    app.get("/closed/")
        .await
        .assert_ok()
        .assert_dont_see("<form action=\"/-/comments\"");

    // WordPress holds a commenter's first comment for a moderator, who hears about it.
    app.post("/-/comments")
        .form(comment("Ana", "First visit."))
        .await
        .assert_ok()
        .assert_header("cache-control", "private, no-store")
        .assert_see("Your comment is awaiting moderation");
    let first = stored().await?;
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].status, "pending");
    mail.assert_queued_where::<CommentNotice>(|queued| {
        queued.has_to("admin@acme.test") && queued.mailable().held && queued.mailable().content == "First visit."
    });
    app.get("/open/").await.assert_dont_see("First visit.");

    // Once one of Ana's comments is approved, her next one shows straight away.
    db::table("comments")
        .filter(db::col("id").eq(first[0].id))
        .update(values! { status: "approved" })
        .await?;
    let response = app.post("/-/comments").form(comment("Ana", "Back again.")).await;
    let second = stored().await?;
    assert_eq!(second[1].status, "approved");
    response
        .assert_status(303)
        .assert_redirect_to(format!("/open/#comment-{}", second[1].id));
    app.get("/open/")
        .await
        .assert_see("First visit.")
        .assert_see("Back again.");
    // The post's author hears about it.
    mail.assert_queued_where::<CommentNotice>(|queued| queued.has_to("ed@acme.test") && !queued.mailable().held);

    // The comment form on pages WordPress served posts to WordPress's own address.
    app.post("/wp-comments-post.php")
        .form(comment("Ana", "From an old page."))
        .await
        .assert_status(303);
    Ok(())
}

#[laravel::test]
async fn comments_that_break_the_rules_are_turned_away(app: Application) -> laravel::Result<()> {
    seed(&[]).await?;

    let mut closed = comment("Ana", "Hello?");
    closed[0] = ("comment_post_ID", "21");
    app.post("/-/comments")
        .form(closed)
        .await
        .assert_status(403)
        .assert_see("Sorry, comments are closed for this item.");

    let mut nameless = comment("", "Who am I?");
    nameless[3] = ("email", "");
    app.post("/-/comments")
        .form(nameless)
        .await
        .assert_status(422)
        .assert_see("Please fill the required fields.")
        .assert_see(r#"<a href="/open/#respond">The open post</a>"#);

    // A bot fills in the field people can't see, and is told it's held.
    let mut bot = comment("Bot", "Buy now");
    bot[6] = ("trap", "https://spam.example");
    app.post("/-/comments")
        .form(bot)
        .await
        .assert_ok()
        .assert_see("Your comment is awaiting moderation");
    assert!(stored().await?.is_empty());
    Ok(())
}

#[laravel::test]
async fn wordpress_discussion_settings_decide_what_waits(app: Application) -> laravel::Result<()> {
    seed(&[
        ("comment_previously_approved", "0"),
        ("disallowed_keys", "casino\nviagra"),
        ("moderation_keys", "crypto"),
    ])
    .await?;

    for text in [
        "A plain comment.",
        "Visit my CASINO today.",
        "Read about crypto.",
        r#"<a href="https://a.example">one</a> and <a href="https://b.example">two</a>"#,
    ] {
        app.post("/-/comments").form(comment("Ana", text)).await;
    }
    let statuses: Vec<String> = stored().await?.into_iter().map(|c| c.status).collect();
    assert_eq!(statuses, ["approved", "trash", "pending", "pending"]);

    // WordPress turns away a fifth comment in under a minute from one address.
    app.post("/-/comments")
        .form(comment("Ana", "One more."))
        .await
        .assert_status(429);
    Ok(())
}

#[laravel::test]
async fn editors_moderate_comments_and_pages_follow(app: Application) -> laravel::Result<()> {
    let editor = seed(&[]).await?;
    db::table("comments")
        .insert(values! {
            id: 9, entry_id: 20, author_name: "Ana", author_email: "ana@example.test", author_url: "",
            content: "Held for now.", status: "pending", created_at: Timestamp::now(),
        })
        .await?;
    app.command("pages:render").await.assert_successful();
    app.get("/open/").await.assert_dont_see("Held for now.");

    app.get("/admin/comments?status=pending")
        .acting_as(&editor)
        .await
        .assert_inertia()
        .component("admin/Comments")
        .equals("comments.data.0.comment.content", "Held for now.")
        .equals("comments.data.0.url", "/open/")
        .equals("counts.pending", 1);

    app.post("/admin/comments/9")
        .form([("status", "approved")])
        .acting_as(&editor)
        .await
        .assert_redirect();
    // The stored page was rendered again, so the comment shows.
    app.get("/open/").await.assert_see("Held for now.");

    app.post("/admin/comments/9")
        .form([("status", "spam")])
        .acting_as(&editor)
        .await
        .assert_redirect();
    app.get("/open/").await.assert_dont_see("Held for now.");

    // Subscribers can log in, but don't moderate.
    let subscriber = create!(User {
        login: "sub",
        name: "Sub",
        email: "sub@acme.test",
        password: "password",
        role: "subscriber",
    })
    .await?;
    app.get("/admin/comments")
        .acting_as(&subscriber)
        .await
        .assert_forbidden();
    app.delete("/admin/comments/9")
        .acting_as(&subscriber)
        .await
        .assert_forbidden();

    app.delete("/admin/comments/9")
        .acting_as(&editor)
        .await
        .assert_redirect();
    assert!(stored().await?.is_empty());
    Ok(())
}
