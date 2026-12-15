//! The admin's media library: uploads, their details, and deleting them. Files
//! go on the `public` disk under WordPress's `2026/12/name.jpg` layout, which on
//! Laravel Cloud is a public bucket, so imported and uploaded files sit side by side.

use laravel::auth::Authenticated;
use laravel::db::{self, col, values};
use laravel::http::Response;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::storage;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use regex::Regex;
use serde::Serialize;

use crate::config::services::WordPress;
use crate::content::{Site, images, pages};
use crate::http::handlers::admin_entries::{can_edit, locked, slug};
use crate::models::User;

/// The disk files are stored on.
pub const DISK: &str = "public";

#[laravel::query]
pub struct Filter {
    /// Words in the title or file name.
    #[default]
    #[validate(max_length(200))]
    search: String,
    /// One item, such as an image block's, to read its sizes.
    id: Option<i64>,
}

#[derive(db::FromRow, Serialize)]
struct Row {
    id: i64,
    title: String,
    file: String,
    mime_type: String,
    alt: String,
    caption: String,
    description: String,
    width: Option<i64>,
    height: Option<i64>,
    author_id: Option<i64>,
    author: Option<String>,
    created_at: Option<Timestamp>,
    #[db(json)]
    #[serde(skip)]
    sizes: Option<serde_json::Value>,
}

/// WordPress's media library: newest first, with each item's details.
pub async fn index(user: Authenticated<User>, Query(filter): Query<Filter>) -> laravel::Result<Page> {
    uploader(&user)?;
    let site = Site::load().await?;
    let media = rows(&filter.search, false)
        .paginate::<Row>(40)
        .await?
        .with_query_string()
        .map(|row| item(&site, &user, row));
    Ok(inertia::render(
        "admin/Media",
        props! { "media" => media, "search" => filter.search.trim(), "locked" => locked() },
    ))
}

/// The newest images, for the edit screen's featured image picker.
pub async fn library(
    user: Authenticated<User>,
    Query(filter): Query<Filter>,
) -> laravel::Result<Json<Vec<serde_json::Value>>> {
    uploader(&user)?;
    let site = Site::load().await?;
    let images: Vec<Row> = rows(&filter.search, true)
        .when_some(filter.id, |query, id| query.filter(col("m.id").eq(id)))
        .limit(60)
        .get()
        .await?;
    Ok(Json(images.into_iter().map(|row| item(&site, &user, row)).collect()))
}

fn rows(search: &str, images_only: bool) -> db::Builder {
    let search = search.trim().to_owned();
    db::table("media as m")
        .left_join("users as u", col("u.id").eq(col("m.author_id")))
        .select((
            col("m.id"),
            col("m.title"),
            col("m.file"),
            col("m.mime_type"),
            col("m.alt"),
            col("m.caption"),
            col("m.description"),
            col("m.width"),
            col("m.height"),
            col("m.author_id"),
            col("u.name").alias("author"),
            col("m.created_at"),
        ))
        .add_select([col("m.sizes")])
        .when(images_only, |query| {
            query.filter(col("m.mime_type").starts_with("image/"))
        })
        .when(!search.is_empty(), |query| {
            query.filter(db::any([
                col("m.title").contains(search.as_str()),
                col("m.file").contains(search.as_str()),
            ]))
        })
        .order_by(col("m.created_at").desc())
        .order_by(col("m.id").desc())
}

fn item(site: &Site, user: &User, row: Row) -> serde_json::Value {
    let url = site.media_url(&row.file);
    // Each size an image block may show, as WordPress's editor offers them.
    let folder = row.file.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut sizes = serde_json::Map::new();
    for (name, size) in row.sizes.iter().flat_map(|s| s.as_object()).flatten() {
        if let Some(file) = size["file"].as_str().filter(|f| !f.contains('/')) {
            let path = if folder.is_empty() {
                file.to_owned()
            } else {
                format!("{folder}/{file}")
            };
            sizes.insert(
                name.clone(),
                serde_json::json!({ "url": site.media_url(&path), "width": size["width"], "height": size["height"] }),
            );
        }
    }
    sizes.insert(
        "full".to_owned(),
        serde_json::json!({ "url": url, "width": row.width, "height": row.height }),
    );
    let date = row.created_at.map(|at| site.date(at));
    let editable = can_edit(user, row.author_id);
    serde_json::json!({ "media": row, "url": url, "sizes": sizes, "date": date, "editable": editable })
}

#[laravel::input]
#[validate(anyone)]
pub struct Upload {
    /// Images, video, audio and PDFs, as WordPress allows by default, checked by
    /// their contents. SVG isn't allowed, because it can carry scripts.
    #[validate(required, mimes("image/*", "video/*", "audio/*", "pdf"), max_kilobytes(15360))]
    file: UploadedFile,
    /// The entry it's uploaded from, which it's attached to as in WordPress.
    entry_id: Option<i64>,
}

/// Stores an upload under this month's folder with a name made from the one it
/// was uploaded with, adding `-1`, `-2` and so on when that's taken, as WordPress does.
pub async fn store(user: Authenticated<User>, Valid(form): Valid<Upload>) -> laravel::Result<Redirect> {
    uploader(&user)?;
    if let Some(reason) = locked() {
        invalid!(file => reason);
    }
    let site = Site::load().await?;
    let now = laravel::now();
    let folder = site.local(Timestamp::now()).strftime("%Y/%m").to_string();
    let original = form.file.client_name().to_owned();
    let stem = original.rsplit_once('.').map_or(original.as_str(), |(stem, _)| stem);
    let extension = form.file.extension().unwrap_or("bin").to_owned();
    let base: String = match slug(stem) {
        name if name.is_empty() => "file".to_owned(),
        name => name.chars().take(100).collect(),
    };
    // Images get WordPress's resized copies, made off the request's thread.
    let made = match form.file.content_type().is_some_and(|mime| mime.starts_with("image/")) {
        true => {
            let bytes = tokio::fs::read(form.file.path()).await?;
            let sizes = site.image_sizes.clone();
            tokio::task::spawn_blocking(move || images::make(&bytes, &sizes))
                .await
                .map_err(|e| laravel::Error::msg(e.to_string()))?
        }
        false => None,
    };
    let suffixes: Vec<&str> = made.iter().flat_map(|m| &m.copies).map(|c| c.suffix.as_str()).collect();

    // A name is taken when the original or any of its copies would overwrite a file.
    let disk = storage::disk(DISK)?;
    let mut stem = base.clone();
    for n in 1.. {
        let mut files = vec![format!("{folder}/{stem}.{extension}")];
        files.extend(
            suffixes
                .iter()
                .map(|suffix| format!("{folder}/{stem}{suffix}.{extension}")),
        );
        let mut free = true;
        for file in &files {
            let taken: Option<i64> = db::query!("SELECT id FROM media WHERE file = {file}").scalar().await?;
            if taken.is_some() || disk.exists(file).await? {
                free = false;
                break;
            }
        }
        if free {
            break;
        }
        stem = format!("{base}-{n}");
    }
    let file = form
        .file
        .store_as(&folder, format!("{stem}.{extension}"))
        .disk(DISK)
        .await?;
    for copy in made.iter().flat_map(|m| &m.copies) {
        disk.put(
            &format!("{folder}/{stem}{}.{extension}", copy.suffix),
            copy.bytes.as_slice(),
        )
        .await?;
    }
    let sizes = made.as_ref().map(|m| m.sizes_for(&stem, &extension));
    let (width, height) = match (&made, imagesize::size(form.file.path())) {
        (Some(made), _) => (Some(made.width), Some(made.height)),
        (None, Ok(size)) => (Some(size.width as i64), Some(size.height as i64)),
        (None, Err(_)) => (None, None),
    };
    let entry_id = match form.entry_id {
        Some(id) => attachable(&user, id).await?,
        None => None,
    };
    let title: String = stem.trim().chars().take(200).collect();
    let id = db::table("media")
        .insert_get_id(
            values! {
                slug: base.as_str(), title: title.as_str(), file: file.as_str(),
                mime_type: form.file.content_type().unwrap_or("application/octet-stream"),
                alt: "", caption: "", description: "", width: width, height: height, sizes: sizes,
                author_id: user.id as i64, entry_id: entry_id, created_at: now.clone(), updated_at: now,
            },
            "id",
        )
        .await?;
    inertia::flash("uploaded", id)?;
    Ok(Redirect::back().with("status", format!("Uploaded {original}.")))
}

/// The entry an upload is attached to, when this user may edit it.
async fn attachable(user: &User, id: i64) -> laravel::Result<Option<i64>> {
    let author: Option<Option<i64>> = db::query!("SELECT author_id FROM entries WHERE id = {id}")
        .scalar()
        .await?;
    Ok(author.filter(|author| can_edit(user, *author)).map(|_| id))
}

#[laravel::input]
#[validate(anyone)]
pub struct Details {
    #[validate(max_length(500))]
    title: Option<String>,
    #[validate(max_length(1000))]
    alt: Option<String>,
    #[validate(max_length(5000))]
    caption: Option<String>,
    #[validate(max_length(65535))]
    description: Option<String>,
}

/// Saves an item's title, alternative text, caption and description, and renders
/// public pages again when a public entry shows it.
pub async fn update(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(form): Valid<Details>,
) -> laravel::Result<Redirect> {
    editable(&user, id).await?;
    if let Some(reason) = locked() {
        invalid!(alt => reason);
    }
    db::table("media")
        .filter(col("id").eq(id))
        .update(values! {
            title: form.title.unwrap_or_default(), alt: form.alt.unwrap_or_default(),
            caption: form.caption.unwrap_or_default(), description: form.description.unwrap_or_default(),
            updated_at: laravel::now(),
        })
        .await?;
    if shown(id).await? {
        pages::refresh().await?;
    }
    Ok(Redirect::back().with("status", "Media updated."))
}

/// Deletes an item and its file. Entries using it as their featured image lose
/// it, as in WordPress.
pub async fn destroy(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    let item = editable(&user, id).await?;
    if let Some(reason) = locked() {
        invalid!(alt => reason);
    }
    let shown = shown(id).await?;
    let disk = storage::disk(DISK)?;
    for file in std::iter::once(item.file.clone()).chain(resized_copies(&item)) {
        disk.delete(&file).await?;
    }
    db::table("entries")
        .filter(col("featured_media_id").eq(id))
        .update(values! { featured_media_id: None::<i64> })
        .await?;
    db::table("media").filter(col("id").eq(id)).delete().await?;
    if shown {
        pages::refresh().await?;
    }
    Ok(Redirect::back().with("status", "Media deleted permanently."))
}

/// Whether a published entry shows an item, as its featured image or attached to it.
async fn shown(id: i64) -> laravel::Result<bool> {
    let found: Option<i64> = db::query!(
        "SELECT e.id FROM entries e WHERE e.status = 'publish'
         AND (e.featured_media_id = {id} OR e.id = (SELECT entry_id FROM media WHERE id = {id})) LIMIT 1"
    )
    .scalar()
    .await?;
    Ok(found.is_some())
}

/// The item's files, when this user may change it.
async fn editable(user: &User, id: i64) -> laravel::Result<Stored> {
    uploader(user)?;
    #[derive(db::FromRow)]
    struct Owned {
        file: String,
        #[db(json)]
        sizes: Option<serde_json::Value>,
        author_id: Option<i64>,
    }
    let found: Option<Owned> = db::query!("SELECT file, sizes, author_id FROM media WHERE id = {id}")
        .select_one_as()
        .await?;
    match found {
        Some(owned) if can_edit(user, owned.author_id) => Ok(Stored {
            file: owned.file,
            sizes: owned.sizes,
        }),
        Some(_) => laravel::abort!(403),
        None => laravel::abort!(404),
    }
}

/// Old links into WordPress's uploads folder, such as images in saved block HTML.
/// While WordPress is imported they go to its own uploads folder. After cutover
/// they go to the file on the media disk. A resized copy WordPress made, such as
/// `boiler-1024x683.jpg`, goes to its original, which may be the `-scaled` copy
/// WordPress keeps of a big image, because only originals are copied over.
pub async fn uploaded(Params(file): Params<String>) -> laravel::Result<Response> {
    let site = Site::load().await?;
    let found = if laravel::config().section::<WordPress>().is_source() {
        Some(file.clone())
    } else if file
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        None
    } else {
        original(&file).await?
    };
    Ok(match found {
        Some(found) => Redirect::to(site.media_url(&found)).permanent().into_response(),
        None => "Not Found".into_response().with_status(404),
    }
    .with_header("cache-control", "public, max-age=0, s-maxage=300"))
}

/// The stored file a path names: an item's original, one of its resized copies,
/// or a file outside the library that was copied over. A resized copy that isn't
/// on the disk, or that WordPress's metadata doesn't list, falls back to its original.
async fn original(file: &str) -> laravel::Result<Option<String>> {
    let disk = storage::disk(DISK)?;
    // `boiler-1024x683.jpg` comes from `boiler.jpg`, or from `boiler-scaled.jpg`,
    // the copy WordPress keeps of a big image, which `boiler.jpg` also stands for.
    let resized = Regex::new(r"^(.+?)(?:-\d+x\d+)?(\.[A-Za-z0-9]+)$").unwrap();
    let mut candidates = vec![file.to_owned()];
    if let Some(parts) = resized.captures(file) {
        candidates.push(format!("{}{}", &parts[1], &parts[2]));
        candidates.push(format!("{}-scaled{}", &parts[1], &parts[2]));
    }
    candidates.dedup();
    let stored: Vec<Stored> = db::table("media")
        .select(["file", "sizes"])
        .filter(col("file").is_in(&candidates))
        .get()
        .await?;
    for candidate in &candidates {
        let Some(item) = stored.iter().find(|s| &s.file == candidate) else {
            continue;
        };
        if candidate != file && resized_copies(item).contains(&file.to_owned()) && disk.exists(file).await? {
            return Ok(Some(file.to_owned()));
        }
        return Ok(Some(item.file.clone()));
    }
    Ok(disk.exists(file).await?.then(|| file.to_owned()))
}

/// An item's file and the resized copies WordPress made of it.
#[derive(db::FromRow)]
pub struct Stored {
    pub file: String,
    #[db(json)]
    pub sizes: Option<serde_json::Value>,
}

/// The paths of an item's resized copies, which sit beside its file.
pub fn resized_copies(item: &Stored) -> Vec<String> {
    let folder = item.file.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut files: Vec<String> = item
        .sizes
        .as_ref()
        .and_then(|sizes| sizes.as_object())
        .into_iter()
        .flatten()
        .filter_map(|(_, size)| size["file"].as_str())
        .filter(|name| !name.is_empty() && !name.contains('/') && !name.starts_with('.'))
        .map(|name| {
            if folder.is_empty() {
                name.to_owned()
            } else {
                format!("{folder}/{name}")
            }
        })
        .collect();
    files.sort();
    files.dedup();
    files
}

/// WordPress's `upload_files`: administrators, editors and authors, not contributors.
pub(crate) fn can_upload(user: &User) -> bool {
    matches!(user.role.as_str(), "administrator" | "editor" | "author")
}

fn uploader(user: &User) -> laravel::Result<()> {
    if !can_upload(user) {
        laravel::abort!(403);
    }
    Ok(())
}
