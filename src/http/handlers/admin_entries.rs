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
use crate::content::{Media, Site, pages};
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
    featured_media_id: Option<i64>,
    seo_title: Option<String>,
    seo_description: Option<String>,
    seo_canonical: Option<String>,
    seo_noindex: bool,
    updated_at: Option<Timestamp>,
}

#[derive(db::FromRow, Serialize)]
struct TermRow {
    id: i64,
    taxonomy: String,
    name: String,
    parent_id: Option<i64>,
}

#[derive(db::FromRow)]
struct Id {
    id: i64,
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
    let id = entry.id;
    let categories: Vec<TermRow> =
        db::query!("SELECT id, taxonomy, name, parent_id FROM terms WHERE taxonomy = 'category' ORDER BY name")
            .select_as()
            .await?;
    let chosen: Vec<TermRow> = db::query!(
        "SELECT t.id, t.taxonomy, t.name, t.parent_id FROM terms t JOIN entry_terms et ON et.term_id = t.id
         WHERE et.entry_id = {id} ORDER BY et.position, t.name"
    )
    .select_as()
    .await?;
    let of = |taxonomy: &'static str| chosen.iter().filter(move |t| t.taxonomy == taxonomy);
    // The site's Yoast templates, which an entry without its own uses.
    let default = |setting: &str| site.seo.get(&format!("{setting}_{}", entry.kind)).cloned();
    let featured: Option<Media> = match entry.featured_media_id {
        Some(media) => {
            db::query!("SELECT id, file, alt, width, height, sizes FROM media WHERE id = {media}")
                .select_one_as()
                .await?
        }
        None => None,
    };
    let featured = featured.map(|m| serde_json::json!({ "id": m.id, "url": site.media_url(&m.file), "alt": m.alt }));
    Ok(inertia::render(
        "admin/Edit",
        props! {
            "entry" => serde_json::json!({
                "id": entry.id, "kind": entry.kind, "title": entry.title, "content": entry.content,
                "status": entry.status, "url": url,
                "updated": entry.updated_at.map(|at| saved_at(&site, at)),
                "categories": of("category").map(|t| t.id).collect::<Vec<_>>(),
                "tags": of("post_tag").map(|t| t.name.clone()).collect::<Vec<_>>(),
                "featured": featured,
                "seo_title": entry.seo_title, "seo_description": entry.seo_description,
                "seo_canonical": entry.seo_canonical, "seo_noindex": entry.seo_noindex,
            }),
            "categories" => categories,
            "seo_defaults" => serde_json::json!({
                "title": default("seo_title"), "description": default("seo_description"),
            }),
            "statuses" => labels(&statuses),
            "locked" => locked(),
            "autosaves" => autosaves(&user, &entry),
            "can_add_categories" => can_manage_categories(&user) && locked().is_none(),
            "palette" => site.palette.clone(),
            "can_upload" => matches!(user.role.as_str(), "administrator" | "editor" | "author"),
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
    /// Category IDs. Posts only, as in WordPress.
    #[serde(default)]
    #[validate(max_items(100))]
    categories: Vec<i64>,
    /// Tag names; new ones are created.
    #[serde(default)]
    #[validate(max_items(100), each(max_length(200)))]
    tags: Vec<String>,
    /// Yoast templates, such as `%%title%% %%sep%% %%sitename%%`.
    #[validate(max_length(500))]
    seo_title: Option<String>,
    #[validate(max_length(2000))]
    seo_description: Option<String>,
    #[validate(url, max_length(500))]
    seo_canonical: Option<String>,
    #[serde(default)]
    seo_noindex: bool,
    /// An image from the media library, or none.
    featured_media_id: Option<i64>,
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

    if let Some(media) = form.featured_media_id {
        let image: Option<i64> = db::query!("SELECT id FROM media WHERE id = {media} AND mime_type LIKE 'image/%'")
            .scalar()
            .await?;
        if image.is_none() {
            invalid!(featured_media_id => "Choose an image from the media library.");
        }
    }

    let (title, content) = (form.title.unwrap_or_default(), form.content.unwrap_or_default());
    let now = laravel::now();
    db::table("entries")
        .filter(col("id").eq(id))
        .update(values! {
            title: title.as_str(), content: content.as_str(), status: form.status.as_str(),
            seo_title: form.seo_title.as_deref(), seo_description: form.seo_description.as_deref(),
            seo_canonical: form.seo_canonical.as_deref(), seo_noindex: form.seo_noindex,
            featured_media_id: form.featured_media_id, updated_at: now.clone(),
        })
        .await?;
    if entry.kind == "post" {
        save_terms(id, &form.categories, &form.tags).await?;
    }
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

#[laravel::input]
#[validate(anyone)]
pub struct AutosaveForm {
    #[validate(max_length(65535))]
    title: Option<String>,
    content: Option<String>,
}

/// Saves a draft's title and content while its author types, as WordPress's
/// autosave does: into the draft itself, without a revision, and leaving its
/// status, terms and SEO for Save. Only the author's own drafts autosave, so an
/// autosave never changes what the site shows or what someone else is writing.
pub async fn autosave(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(form): Valid<AutosaveForm>,
) -> laravel::Result<Json<serde_json::Value>> {
    let entry = editable(&user, id).await?;
    if !autosaves(&user, &entry) {
        laravel::abort!(409);
    }
    let now = Timestamp::now();
    db::table("entries")
        .filter(col("id").eq(id))
        .filter(col("status").eq("draft"))
        .update(values! {
            title: form.title.unwrap_or_default(), content: form.content.unwrap_or_default(), updated_at: now,
        })
        .await?;
    Ok(Json(
        serde_json::json!({ "updated": saved_at(&Site::load().await?, now) }),
    ))
}

/// Whether the editor autosaves this entry for this user: their own draft, once
/// WordPress no longer owns the content.
fn autosaves(user: &User, entry: &Editing) -> bool {
    locked().is_none() && entry.status == "draft" && entry.author_id == Some(user.id as i64)
}

#[laravel::input]
#[validate(anyone)]
pub struct CategoryForm {
    #[validate(required, max_length(200))]
    name: String,
    parent_id: Option<i64>,
}

/// Adds a category from the edit screen, as WordPress's "Add New Category" does
/// for users who can manage categories. A name already used under the same
/// parent is refused, and the slug is made unique as `wp_unique_term_slug` makes it.
pub async fn store_category(
    user: Authenticated<User>,
    Valid(form): Valid<CategoryForm>,
) -> laravel::Result<Json<serde_json::Value>> {
    if !can_manage_categories(&user) {
        laravel::abort!(403);
    }
    if let Some(reason) = locked() {
        invalid!(name => reason);
    }
    let name = form.name.trim();
    let base = slug(name);
    if base.is_empty() {
        invalid!(name => "A category name needs at least one letter or number.");
    }
    let parent = match form.parent_id {
        Some(parent) => {
            let found: Option<i64> = db::query!("SELECT id FROM terms WHERE id = {parent} AND taxonomy = 'category'")
                .scalar()
                .await?;
            if found.is_none() {
                invalid!(parent_id => "Choose a parent from the list.");
            }
            Some(parent)
        }
        None => None,
    };
    let under = parent.unwrap_or(0);
    let clash: Option<i64> = db::query!(
        "SELECT id FROM terms WHERE taxonomy = 'category' AND LOWER(name) = LOWER({name})
         AND COALESCE(parent_id, 0) = {under}"
    )
    .scalar()
    .await?;
    if clash.is_some() {
        invalid!(name => "A term with the name provided already exists with this parent.");
    }

    let unique = unique_category_slug(&base, parent).await?;
    let id = db::table("terms")
        .insert_get_id(
            values! { taxonomy: "category", name: name, slug: unique.as_str(), description: "", parent_id: parent },
            "id",
        )
        .await?;
    // A Categories block that shows empty categories lists it at once.
    pages::refresh().await?;
    Ok(Json(serde_json::json!({ "id": id, "name": name, "parent_id": parent })))
}

/// A category slug no other category has: WordPress's `wp_unique_term_slug`
/// first adds each parent's slug in turn, nearest first, then `-2`, `-3` and on.
async fn unique_category_slug(base: &str, parent: Option<i64>) -> laravel::Result<String> {
    async fn taken(slug: String) -> laravel::Result<bool> {
        let found: Option<i64> = db::query!("SELECT id FROM terms WHERE taxonomy = 'category' AND slug = {slug}")
            .scalar()
            .await?;
        Ok(found.is_some())
    }
    let mut slug = base.to_owned();
    if !taken(slug.clone()).await? {
        return Ok(slug);
    }
    let mut next = parent;
    while let Some(parent) = next {
        let row: Option<(String, Option<i64>)> = db::query!("SELECT slug, parent_id FROM terms WHERE id = {parent}")
            .select_one_as()
            .await?;
        let Some((parent_slug, grandparent)) = row else { break };
        slug = format!("{slug}-{parent_slug}");
        if !taken(slug.clone()).await? {
            return Ok(slug);
        }
        next = grandparent;
    }
    let mut number = 2;
    while taken(format!("{slug}-{number}")).await? {
        number += 1;
    }
    Ok(format!("{slug}-{number}"))
}

/// WordPress's `manage_categories`: administrators and editors.
fn can_manage_categories(user: &User) -> bool {
    matches!(user.role.as_str(), "administrator" | "editor")
}

/// When an entry was last saved, as the edit screen shows it, such as "December 13, 2026 at 3:42 pm".
fn saved_at(site: &Site, at: Timestamp) -> String {
    format!("{} at {}", site.date(at), site.local(at).strftime("%-I:%M %P"))
}

/// Replaces a post's categories and tags, keeping its other terms, such as its
/// format. Unknown category IDs are ignored, and tags are found by slug or created.
async fn save_terms(id: i64, categories: &[i64], tags: &[String]) -> laravel::Result<()> {
    let mut terms: Vec<i64> = db::table("terms")
        .select(["id"])
        .filter(col("taxonomy").eq("category"))
        .filter(col("id").is_in(categories))
        .get::<Id>()
        .await?
        .into_iter()
        .map(|row| row.id)
        .collect();
    terms.sort_by_key(|term| categories.iter().position(|c| c == term));
    // As in WordPress's classic editor, a post saved with no category gets the site's default.
    if terms.is_empty() {
        let setting: Option<serde_json::Value> =
            db::query!("SELECT value FROM settings WHERE key = 'default_category'")
                .scalar()
                .await?;
        if let Some(default) = setting.and_then(|v| v.as_str().and_then(|id| id.parse::<i64>().ok())) {
            let found: Option<i64> = db::query!("SELECT id FROM terms WHERE id = {default} AND taxonomy = 'category'")
                .scalar()
                .await?;
            terms.extend(found);
        }
    }
    for name in tags.iter().map(|name| name.trim()).filter(|name| !name.is_empty()) {
        let slug = slug(name);
        let found: Option<i64> = db::query!("SELECT id FROM terms WHERE taxonomy = 'post_tag' AND slug = {slug}")
            .scalar()
            .await?;
        let tag = match found {
            Some(tag) => tag,
            None => {
                db::table("terms")
                    .insert_get_id(
                        values! { taxonomy: "post_tag", name: name, slug: slug.as_str(), description: "" },
                        "id",
                    )
                    .await?
            }
        };
        if !terms.contains(&tag) {
            terms.push(tag);
        }
    }

    db::query!(
        "DELETE FROM entry_terms WHERE entry_id = {id}
         AND term_id IN (SELECT id FROM terms WHERE taxonomy IN ('category', 'post_tag'))"
    )
    .delete()
    .await?;
    for (position, term) in terms.iter().enumerate() {
        let position = position as i64;
        db::table("entry_terms")
            .insert(values! { entry_id: id, term_id: *term, position: position })
            .await?;
    }
    Ok(())
}

/// A term's slug as WordPress makes one: lowercase words joined by hyphens.
pub(crate) fn slug(name: &str) -> String {
    let lower: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let joined = lower
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    joined.chars().take(200).collect()
}

/// Why saving is turned off, if it is: while a WordPress site is still imported,
/// it owns the content and the next import would replace any edit made here.
pub(crate) fn locked() -> Option<&'static str> {
    laravel::config().section::<WordPress>().is_source().then_some(
        "WordPress is still imported every minute, so it owns the content until cutover. Edit it in WordPress for now.",
    )
}

async fn editable(user: &User, id: i64) -> laravel::Result<Editing> {
    let entry: Option<Editing> = db::query!(
        "SELECT id, type, title, content, status, path, author_id, featured_media_id, seo_title, seo_description,
                seo_canonical, seo_noindex, updated_at FROM entries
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
pub(crate) fn can_edit(user: &User, author_id: Option<i64>) -> bool {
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
