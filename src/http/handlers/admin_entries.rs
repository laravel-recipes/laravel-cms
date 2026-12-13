//! Posts and pages in the admin: lists with WordPress's status filters, and the
//! edit screen. Content is saved in WordPress's block format, which the editor
//! reads and writes, and public pages are rendered again when a public entry changes.

use laravel::auth::Authenticated;
use laravel::db::{self, col, values};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;

use crate::config::services::WordPress;
use crate::content::{Site, pages};
use crate::models::User;

/// The statuses an entry can have, with the labels WordPress gives them.
const STATUSES: &[(&str, &str)] = &[
    ("publish", "Published"),
    ("future", "Scheduled"),
    ("draft", "Draft"),
    ("pending", "Pending"),
    ("private", "Private"),
    ("trash", "Trash"),
];

#[laravel::query]
pub struct Filter {
    /// `post` or `page`.
    #[default]
    kind: String,
    /// One status, or empty for every status but trash, as in WordPress.
    #[default]
    status: String,
    /// Words in the title.
    #[default]
    #[validate(max_length(200))]
    search: String,
}

#[derive(db::FromRow, Serialize)]
struct Row {
    id: i64,
    title: String,
    status: String,
    path: Option<String>,
    author_id: Option<i64>,
    author: Option<String>,
    published_at: Option<Timestamp>,
    updated_at: Option<Timestamp>,
}

#[derive(db::FromRow)]
struct Count {
    status: String,
    count: i64,
}

pub async fn index(user: Authenticated<User>, Query(filter): Query<Filter>) -> laravel::Result<Page> {
    let kind = if filter.kind == "page" { "page" } else { "post" };
    let site = Site::load().await?;
    let statuses: Vec<&str> = match STATUSES.iter().find(|(status, _)| *status == filter.status) {
        Some((status, _)) => vec![status],
        None => STATUSES.iter().map(|(s, _)| *s).filter(|s| *s != "trash").collect(),
    };
    let search = filter.search.trim();
    let entries = db::table("entries as e")
        .left_join("users as u", col("u.id").eq(col("e.author_id")))
        .select((
            col("e.id"),
            col("e.title"),
            col("e.status"),
            col("e.path"),
            col("e.author_id"),
            col("u.name").alias("author"),
            col("e.published_at"),
            col("e.updated_at"),
        ))
        .filter(col("e.type").eq(kind))
        .filter(col("e.status").is_in(statuses))
        .when(!search.is_empty(), |query| {
            query.filter(col("e.title").contains(search))
        })
        .order_by(col("e.created_at").desc())
        .order_by(col("e.id").desc())
        .paginate::<Row>(20)
        .await?
        .with_query_string()
        .map(|row| {
            let editable = can_edit(&user, row.author_id);
            let url = (row.status == "publish")
                .then(|| row.path.as_deref().map(|path| site.url(row.id, path)))
                .flatten();
            let date = row.published_at.or(row.updated_at).map(|at| site.date(at));
            serde_json::json!({ "entry": row, "url": url, "date": date, "editable": editable })
        });
    let counts: Vec<Count> =
        db::query!("SELECT status, COUNT(*) AS count FROM entries WHERE type = {kind} GROUP BY status")
            .select_as()
            .await?;
    let counts: serde_json::Map<String, serde_json::Value> =
        counts.into_iter().map(|c| (c.status, c.count.into())).collect();
    Ok(inertia::render(
        "admin/Entries",
        props! {
            "kind" => kind, "entries" => entries, "counts" => counts, "statuses" => labels(STATUSES),
            "status" => filter.status, "search" => search,
        },
    ))
}

#[derive(db::FromRow)]
struct Editing {
    id: i64,
    #[db(rename = "type")]
    kind: String,
    title: String,
    content: String,
    status: String,
    path: Option<String>,
    author_id: Option<i64>,
    updated_at: Option<Timestamp>,
}

pub async fn edit(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Page> {
    let entry = editable(&user, id).await?;
    let site = Site::load().await?;
    let url = entry.path.as_deref().map(|path| site.url(entry.id, path));
    let statuses: Vec<_> = STATUSES
        .iter()
        .filter(|(status, _)| *status != "trash" && *status != "future")
        .filter(|(status, _)| can_publish(&user) || matches!(*status, "draft" | "pending"))
        .copied()
        .collect();
    Ok(inertia::render(
        "admin/Edit",
        props! {
            "entry" => serde_json::json!({
                "id": entry.id, "kind": entry.kind, "title": entry.title, "content": entry.content,
                "status": entry.status, "url": url,
                "updated": entry.updated_at.map(|at| format!("{} at {}", site.date(at), site.local(at).strftime("%-I:%M %P"))),
            }),
            "statuses" => labels(&statuses),
            "locked" => locked(),
        },
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct EntryForm {
    #[validate(max_length(65535))]
    title: Option<String>,
    content: Option<String>,
    #[validate(required, one_of("publish", "draft", "pending", "private"))]
    status: String,
}

/// Saves an entry's title, content and status, keeps a revision of what was
/// saved, as WordPress does, and renders the public pages again when the entry
/// is or was public.
pub async fn update(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(form): Valid<EntryForm>,
) -> laravel::Result<Redirect> {
    let entry = editable(&user, id).await?;
    if let Some(reason) = locked() {
        invalid!(status => reason);
    }
    let publishes = matches!(form.status.as_str(), "publish" | "private");
    if publishes && !can_publish(&user) && entry.status != form.status {
        invalid!(status => "You can submit this for review, but an editor publishes it.");
    }
    if form.status == "publish" && entry.path.is_none() {
        invalid!(status => "This entry has no URL yet, so it can't be published from here.");
    }

    let (title, content) = (form.title.unwrap_or_default(), form.content.unwrap_or_default());
    let now = laravel::now();
    db::table("entries")
        .filter(col("id").eq(id))
        .update(values! { title: title.as_str(), content: content.as_str(), status: form.status.as_str(), updated_at: now.clone() })
        .await?;
    if form.status == "publish" {
        db::table("entries")
            .filter(col("id").eq(id))
            .filter(col("published_at").is_null())
            .update(values! { published_at: now.clone() })
            .await?;
    }
    if title != entry.title || content != entry.content {
        db::table("entry_revisions")
            .insert(values! {
                entry_id: id, author_id: user.id as i64, title: title.as_str(), content: content.as_str(),
                excerpt: "", created_at: now,
            })
            .await?;
    }
    if form.status == "publish" || entry.status == "publish" {
        pages::refresh().await?;
    }
    let noun = if entry.kind == "page" { "Page" } else { "Post" };
    let done = match form.status.as_str() {
        "publish" => format!("{noun} updated."),
        "pending" => format!("{noun} submitted for review."),
        "private" => format!("{noun} saved as private."),
        _ => format!("{noun} saved as a draft."),
    };
    Ok(Redirect::back().with("status", done))
}

/// Why saving is turned off, if it is: while a WordPress site is still imported,
/// it owns the content and the next import would replace any edit made here.
fn locked() -> Option<&'static str> {
    laravel::config().section::<WordPress>().is_source().then_some(
        "WordPress is still imported every minute, so it owns the content until cutover. Edit it in WordPress for now.",
    )
}

async fn editable(user: &User, id: i64) -> laravel::Result<Editing> {
    let entry: Option<Editing> = db::query!(
        "SELECT id, type, title, content, status, path, author_id, updated_at FROM entries
         WHERE id = {id} AND type IN ('post', 'page')"
    )
    .select_one_as()
    .await?;
    match entry {
        Some(entry) if can_edit(user, entry.author_id) => Ok(entry),
        Some(_) => laravel::abort!(403),
        None => laravel::abort!(404),
    }
}

/// WordPress's roles: administrators and editors edit everything, authors and
/// contributors their own entries, and subscribers nothing.
fn can_edit(user: &User, author_id: Option<i64>) -> bool {
    match user.role.as_str() {
        "administrator" | "editor" => true,
        "author" | "contributor" => author_id == Some(user.id as i64),
        _ => false,
    }
}

/// Contributors write drafts and submit them for review; everyone above them publishes.
fn can_publish(user: &User) -> bool {
    matches!(user.role.as_str(), "administrator" | "editor" | "author")
}

fn labels(statuses: &[(&str, &str)]) -> Vec<serde_json::Value> {
    statuses
        .iter()
        .map(|(value, label)| serde_json::json!({ "value": value, "label": label }))
        .collect()
}
