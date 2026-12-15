//! Comments: visitors post them on the public site, and editors moderate them in
//! the admin. Posting follows WordPress's discussion settings, so a site's first
//! comments are held for moderation as they were in WordPress.

use laravel::auth::Authenticated;
use laravel::db::{self, col, values};
use laravel::http::{Request, Response};
use laravel::inertia::{self, Page, props};
use laravel::mail;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::time::Timestamp;
use laravel::view::Html;
use regex::Regex;
use serde::Serialize;

use crate::content::render::escape;
use crate::content::{Entry, Site, pages};
use crate::mail::CommentNotice;
use crate::models::User;

const STATUSES: &[&str] = &["approved", "pending", "spam", "trash"];

/// Where the IDs of comments posted here start. Imports keep WordPress's IDs and
/// run while WordPress still takes comments, so comments posted here need IDs
/// WordPress won't reach, or the next import would overwrite them.
pub const FIRST_ID: i64 = 1_000_000_000;

/// WordPress's comment form, which posts here from the cached public pages. It
/// runs without a session, so a forged post can't act as anyone, and the form
/// needs no CSRF token, as WordPress's anonymous form needs none.
#[laravel::input]
pub struct NewComment {
    #[serde(rename = "comment_post_ID")]
    entry: Option<i64>,
    comment_parent: Option<i64>,
    comment: Option<String>,
    author: Option<String>,
    email: Option<String>,
    url: Option<String>,
    /// A field people can't see, so only bots fill it in.
    trap: Option<String>,
}

pub async fn store(request: Request) -> laravel::Result<Response> {
    let form: NewComment = request.parse()?;
    let site = Site::load().await?;

    // WordPress turns away a second comment from the same address within 15 seconds.
    let ip = request.ip().to_string();
    let limit = Limit::per_minute(4);
    let key = format!("comment:{ip}");
    if rate_limit::check(&key, limit).await?.is_err() {
        return failure(&site, 429, "You are posting comments too quickly. Slow down.", None).await;
    }
    rate_limit::hit(&key, limit).await?;

    let entry = match form.entry {
        Some(id) => Entry::published(id).await?.filter(|entry| entry.path.is_some()),
        None => None,
    };
    let Some(entry) = entry else {
        return failure(&site, 404, "Sorry, that item doesn't exist.", None).await;
    };
    let url = site.url(entry.id, entry.path.as_deref().unwrap_or_default());
    let back = Some((url.as_str(), entry.title.as_str()));
    if !entry.takes_comments(&site) {
        return failure(&site, 403, "Sorry, comments are closed for this item.", back).await;
    }
    if form.trap.is_some_and(|trap| !trap.is_empty()) {
        return held(&site, &url, &entry.title).await;
    }

    let text = |value: Option<String>| value.unwrap_or_default().trim().to_owned();
    let (content, author, email) = (text(form.comment), text(form.author), text(form.email));
    let link = website(&text(form.url));
    let rules = &site.comments;
    let problem = if rules.require_name_email && (author.is_empty() || email.is_empty()) {
        Some("Please fill the required fields.")
    } else if !email.is_empty() && !Regex::new(r"^[^@\s]+@[^@\s]+\.[^@\s]+$").unwrap().is_match(&email) {
        Some("Please enter a valid email address.")
    } else if content.is_empty() {
        Some("Please type your comment text.")
    } else if author.chars().count() > 245 {
        Some("Your name is too long.")
    } else if email.chars().count() > 100 {
        Some("Your email address is too long.")
    } else if link.chars().count() > 200 {
        Some("Your URL is too long.")
    } else if content.chars().count() > 65525 {
        Some("Your comment is too long.")
    } else {
        None
    };
    if let Some(problem) = problem {
        return failure(&site, 422, problem, back).await;
    }

    let parent = form.comment_parent.filter(|id| *id > 0);
    if let Some(parent) = parent {
        let replyable = db::table("comments")
            .filter(col("id").eq(parent))
            .filter(col("entry_id").eq(entry.id))
            .filter(col("status").eq("approved"))
            .count()
            .await?;
        if replyable == 0 {
            return failure(
                &site,
                403,
                "Sorry, replies to unapproved comments are not allowed.",
                back,
            )
            .await;
        }
    }

    let id = entry.id;
    let duplicates: Option<i64> = db::query!(
        "SELECT COUNT(*) FROM comments WHERE entry_id = {id} AND content = {content}
            AND (author_email = {email} OR author_name = {author})"
    )
    .scalar()
    .await?;
    if duplicates.unwrap_or_default() > 0 {
        let message = "Duplicate comment detected; it looks as though you\u{2019}ve already said that!";
        return failure(&site, 409, message, back).await;
    }

    let user_agent = request.header("user-agent").unwrap_or_default();
    let status = judge(&site, [&author, &email, &link, &content, &ip, user_agent]).await?;
    let row = values! {
        entry_id: entry.id, parent_id: parent, user_id: None::<i64>,
        author_name: author.as_str(), author_email: email.as_str(), author_url: link.as_str(),
        content: content.as_str(), status: status, "type": "comment", created_at: laravel::now(),
    };
    let comment_id = insert(row).await?;
    notify(&site, &entry, &url, status, &author, &email, &content).await;

    if status != "approved" {
        // Spam looks held too, so a spammer learns nothing.
        return held(&site, &url, &entry.title).await;
    }
    // The comment shows once its pages are rendered again and purged from the edge.
    pages::refresh().await?;
    Ok(Redirect::to(format!("{url}#comment-{comment_id}"))
        .status(303)
        .into_response()
        .with_header("cache-control", "private, no-store"))
}

/// Stores a new comment under the next ID from `FIRST_ID` and returns it. A comment
/// posted at the same moment can take that ID first, so the insert is tried again.
async fn insert(row: db::Values) -> laravel::Result<i64> {
    let first = FIRST_ID;
    let mut attempt = 0;
    loop {
        let last: Option<i64> = db::query!("SELECT MAX(id) FROM comments WHERE id >= {first}")
            .scalar::<Option<i64>>()
            .await?
            .flatten();
        let id = last.map_or(first, |last| last + 1);
        match db::table("comments").insert(row.clone().set("id", id)).await {
            Ok(_) => return Ok(id),
            Err(_) if attempt < 3 => attempt += 1,
            Err(error) => return Err(error),
        }
    }
}

/// What WordPress decides for a new comment: `trash` when it uses a disallowed word,
/// `pending` when it must wait for a moderator, else `approved`. `fields` are the
/// commenter's name, email, website, comment, IP address and browser, which the
/// site's word lists are checked against.
async fn judge(site: &Site, fields: [&str; 6]) -> laravel::Result<&'static str> {
    let rules = &site.comments;
    let uses = |words: &[String]| {
        let fields: Vec<String> = fields.iter().map(|field| field.to_lowercase()).collect();
        words
            .iter()
            .any(|word| fields.iter().any(|field| field.contains(word.as_str())))
    };
    if uses(&rules.disallowed_keys) {
        return Ok("trash");
    }
    let [author, email, _, content, ..] = fields;
    let links = Regex::new(r"(?i)<a [^>]*href").unwrap().find_iter(content).count();
    if rules.moderation || (rules.max_links > 0 && links >= rules.max_links) || uses(&rules.moderation_keys) {
        return Ok("pending");
    }
    if rules.previously_approved {
        let approved = !author.is_empty()
            && !email.is_empty()
            && db::table("comments")
                .filter(col("author_name").eq(author))
                .filter(col("author_email").eq(email))
                .filter(col("status").eq("approved"))
                .count()
                .await?
                > 0;
        if !approved {
            return Ok("pending");
        }
    }
    Ok("approved")
}

/// A commenter's website as WordPress keeps it: with a scheme, and only on the web.
fn website(url: &str) -> String {
    if url.is_empty() {
        return String::new();
    }
    let url = match url.contains("://") {
        true => url.to_owned(),
        false => format!("http://{url}"),
    };
    let lower = url.to_lowercase();
    match lower.starts_with("http://") || lower.starts_with("https://") {
        true => url,
        false => String::new(),
    }
}

/// Emails a new comment as WordPress does: held ones to the site's admin to
/// moderate, and approved ones to the entry's author. Mail that fails is logged,
/// since the comment is already saved.
async fn notify(site: &Site, entry: &Entry, url: &str, status: &str, author: &str, email: &str, content: &str) {
    let recipient = match status {
        "pending" if site.comments.notify_moderators && !site.admin_email.is_empty() => Some(site.admin_email.clone()),
        "approved" if site.comments.notify_authors => match entry.author_id {
            Some(id) => User::find(id as u64)
                .await
                .ok()
                .flatten()
                .map(|user| user.email)
                .filter(|to| !to.is_empty() && !to.eq_ignore_ascii_case(email)),
            None => None,
        },
        _ => None,
    };
    let Some(recipient) = recipient else { return };
    let held = status == "pending";
    let notice = CommentNotice {
        subject: match held {
            true => format!("[{}] Please moderate: \"{}\"", site.name, entry.title),
            false => format!("[{}] Comment: \"{}\"", site.name, entry.title),
        },
        held,
        entry_title: entry.title.clone(),
        entry_url: pages::absolute(url),
        author: author.to_owned(),
        email: email.to_owned(),
        content: content.to_owned(),
        moderate_url: pages::absolute("/admin/comments?status=pending"),
    };
    if let Err(error) = mail::to(recipient.as_str()).queue(notice).await {
        tracing::warn!(%error, "couldn't queue the email about a new comment");
    }
}

async fn held(site: &Site, url: &str, title: &str) -> laravel::Result<Response> {
    let html = format!(
        "<p>Thanks! Your comment is awaiting moderation. It will appear on <a href=\"{}\">{}</a> once it's approved.</p>",
        escape(url),
        escape(title),
    );
    message(site, 200, "Your comment is awaiting moderation", &html).await
}

/// WordPress's "Comment Submission Failure" page, with a way back to the entry.
async fn failure(site: &Site, status: u16, problem: &str, back: Option<(&str, &str)>) -> laravel::Result<Response> {
    let mut html = format!("<p><strong>Error:</strong> {}</p>", escape(problem));
    if let Some((url, title)) = back {
        html.push_str(&format!(
            "<p>Use your browser\u{2019}s Back button to return to your comment, or go back to <a href=\"{}#respond\">{}</a>.</p>",
            escape(url),
            escape(title),
        ));
    }
    message(site, status, "Comment Submission Failure", &html).await
}

async fn message(site: &Site, status: u16, title: &str, html: &str) -> laravel::Result<Response> {
    let page = pages::message(site, status, title, html).await?;
    Ok(Html::raw(page.html)
        .into_response()
        .with_status(page.status)
        .with_header("cache-control", "private, no-store")
        .with_header("x-robots-tag", "noindex"))
}

#[laravel::query]
pub struct Filter {
    /// One status, or empty for comments that are approved or waiting.
    #[default]
    status: String,
}

#[derive(db::FromRow, Serialize)]
struct Row {
    id: i64,
    entry_id: i64,
    parent_id: Option<i64>,
    entry_title: Option<String>,
    entry_path: Option<String>,
    author_name: String,
    author_email: String,
    author_url: String,
    content: String,
    status: String,
    created_at: Option<Timestamp>,
}

#[derive(db::FromRow)]
struct Count {
    status: String,
    count: i64,
}

/// Comments to moderate, newest first, as WordPress's Comments screen lists them.
pub async fn index(user: Authenticated<User>, Query(filter): Query<Filter>) -> laravel::Result<Page> {
    moderator(&user)?;
    let site = Site::load().await?;
    let shown: Vec<&str> = match STATUSES.contains(&filter.status.as_str()) {
        true => vec![filter.status.as_str()],
        false => vec!["approved", "pending"],
    };
    let comments = db::table("comments as c")
        .left_join("entries as e", col("e.id").eq(col("c.entry_id")))
        .select((
            col("c.id"),
            col("c.entry_id"),
            col("c.parent_id"),
            col("e.title").alias("entry_title"),
            col("e.path").alias("entry_path"),
            col("c.author_name"),
            col("c.author_email"),
            col("c.author_url"),
            col("c.content"),
            col("c.status"),
            col("c.created_at"),
        ))
        .filter(col("c.type").eq("comment"))
        .filter(col("c.status").is_in(shown))
        .order_by(col("c.created_at").desc())
        .order_by(col("c.id").desc())
        .paginate::<Row>(20)
        .await?
        .with_query_string()
        .map(|row| {
            let url = row.entry_path.as_deref().map(|path| site.url(row.entry_id, path));
            let date = row.created_at.map(|at| site.date(at));
            serde_json::json!({ "comment": row, "url": url, "date": date })
        });
    let counts: Vec<Count> =
        db::query!("SELECT status, COUNT(*) AS count FROM comments WHERE type = 'comment' GROUP BY status")
            .select_as()
            .await?;
    let counts: serde_json::Map<String, serde_json::Value> =
        counts.into_iter().map(|c| (c.status, c.count.into())).collect();
    Ok(inertia::render(
        "admin/Comments",
        props! { "comments" => comments, "counts" => counts, "status" => filter.status },
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct Moderation {
    #[validate(required, one_of("approved", "pending", "spam", "trash"))]
    status: String,
}

/// Approves, holds, spams or trashes a comment. Pages show approved comments only,
/// so they're rendered again when a comment starts or stops being approved.
pub async fn update(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(form): Valid<Moderation>,
) -> laravel::Result<Redirect> {
    moderator(&user)?;
    let was = status_of(id).await?;
    db::table("comments")
        .filter(col("id").eq(id))
        .update(values! { status: form.status.as_str() })
        .await?;
    if was == "approved" || form.status == "approved" {
        pages::refresh().await?;
    }
    let done = match form.status.as_str() {
        "approved" => "Comment approved.",
        "pending" => "Comment unapproved.",
        "spam" => "Comment marked as spam.",
        _ => "Comment moved to the trash.",
    };
    Ok(Redirect::back().with("status", done))
}

/// Deletes a comment for good. Its replies move up to its own parent, as in WordPress.
pub async fn destroy(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    moderator(&user)?;
    let was = status_of(id).await?;
    let parent: Option<i64> = db::query!("SELECT parent_id FROM comments WHERE id = {id}")
        .scalar::<Option<i64>>()
        .await?
        .flatten();
    db::table("comments")
        .filter(col("parent_id").eq(id))
        .update(values! { parent_id: parent })
        .await?;
    db::table("comments").filter(col("id").eq(id)).delete().await?;
    if was == "approved" {
        pages::refresh().await?;
    }
    Ok(Redirect::back().with("status", "Comment deleted permanently."))
}

async fn status_of(id: i64) -> laravel::Result<String> {
    let status: Option<String> = db::query!("SELECT status FROM comments WHERE id = {id}")
        .scalar()
        .await?;
    match status {
        Some(status) => Ok(status),
        None => laravel::abort!(404),
    }
}

/// WordPress's `moderate_comments`: administrators and editors.
pub(crate) fn can_moderate(user: &User) -> bool {
    matches!(user.role.as_str(), "administrator" | "editor")
}

/// Only administrators and editors moderate comments, as in WordPress.
fn moderator(user: &User) -> laravel::Result<()> {
    if !can_moderate(user) {
        laravel::abort!(403);
    }
    Ok(())
}
