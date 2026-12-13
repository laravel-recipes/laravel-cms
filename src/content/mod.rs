//! The public site's content: entries, the site's settings and its menu.

pub mod blocks;
pub mod pages;
pub mod render;
pub mod seo;

use std::collections::HashMap;

use laravel::db;
use laravel::time::{Dates, Timestamp};
use serde::Serialize;
use serde_json::Value;

#[derive(db::FromRow, Serialize)]
pub struct Entry {
    pub id: i64,
    #[db(rename = "type")]
    pub kind: String,
    pub path: Option<String>,
    pub title: String,
    #[serde(skip)]
    pub content: String,
    pub author_id: Option<i64>,
    pub featured_media_id: Option<i64>,
    pub seo_title: Option<String>,
    pub seo_description: Option<String>,
    pub seo_canonical: Option<String>,
    pub seo_noindex: bool,
    #[serde(skip)]
    pub published_at: Option<Timestamp>,
}

impl Entry {
    pub async fn published_at_path(path: &str) -> laravel::Result<Option<Self>> {
        db::query!(
            "SELECT id, type, path, title, content, author_id, featured_media_id, seo_title, seo_description,
                    seo_canonical, seo_noindex, published_at
             FROM entries WHERE path = {path} AND status = 'publish'"
        )
        .select_one_as()
        .await
    }

    pub async fn published(id: i64) -> laravel::Result<Option<Self>> {
        db::query!(
            "SELECT id, type, path, title, content, author_id, featured_media_id, seo_title, seo_description,
                    seo_canonical, seo_noindex, published_at
             FROM entries WHERE id = {id} AND status = 'publish'"
        )
        .select_one_as()
        .await
    }

    /// Every entry that answers on a public URL.
    /// An entry someone may share with a signed link: published or private, with a URL.
    pub async fn shareable(id: i64) -> laravel::Result<Option<Self>> {
        db::query!(
            "SELECT id, type, path, title, content, author_id, featured_media_id, seo_title, seo_description,
                    seo_canonical, seo_noindex, published_at
             FROM entries WHERE id = {id} AND status IN ('publish', 'private') AND path IS NOT NULL"
        )
        .select_one_as()
        .await
    }

    pub async fn public() -> laravel::Result<Vec<Self>> {
        db::query!(
            "SELECT id, type, path, title, content, author_id, featured_media_id, seo_title, seo_description,
                    seo_canonical, seo_noindex, published_at
             FROM entries WHERE status = 'publish' AND path IS NOT NULL ORDER BY id"
        )
        .select_as()
        .await
    }

    pub async fn latest_posts(limit: i64) -> laravel::Result<Vec<Self>> {
        db::query!(
            "SELECT id, type, path, title, content, author_id, featured_media_id, seo_title, seo_description,
                    seo_canonical, seo_noindex, published_at
             FROM entries WHERE type = 'post' AND status = 'publish' AND path IS NOT NULL
             ORDER BY published_at DESC LIMIT {limit}"
        )
        .select_as()
        .await
    }

    pub fn date(&self) -> Option<String> {
        self.published_at.map(|at| at.format("%B %-d, %Y"))
    }
}

#[derive(db::FromRow)]
pub struct Media {
    pub id: i64,
    pub file: String,
    pub alt: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

impl Media {
    /// The images attached to an entry, plus any others it names by ID.
    pub async fn for_entry(entry_id: i64, ids: &[i64]) -> laravel::Result<Vec<Self>> {
        let mut media: Vec<Self> =
            db::query!("SELECT id, file, alt, width, height FROM media WHERE entry_id = {entry_id} ORDER BY id")
                .select_as()
                .await?;
        for &id in ids {
            if media.iter().all(|m| m.id != id) {
                let found: Option<Self> = db::query!("SELECT id, file, alt, width, height FROM media WHERE id = {id}")
                    .select_one_as()
                    .await?;
                media.extend(found);
            }
        }
        Ok(media)
    }
}

#[derive(db::FromRow)]
struct Setting {
    key: String,
    #[db(json)]
    value: Value,
}

#[derive(db::FromRow)]
struct MenuRow {
    id: i64,
    parent_id: Option<i64>,
    title: String,
    kind: String,
    url: Option<String>,
    target_path: Option<String>,
    target_id: Option<i64>,
    target_title: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct MenuItem {
    pub title: String,
    pub url: String,
    pub children: Vec<MenuItem>,
}

/// The site-wide settings imported from WordPress, and its main menu.
#[derive(Serialize)]
pub struct Site {
    pub name: String,
    pub tagline: String,
    pub menu: Vec<MenuItem>,
    #[serde(skip)]
    pub front_page_id: Option<i64>,
    #[serde(skip)]
    pub posts_page_id: Option<i64>,
    #[serde(skip)]
    pub uploads_url: String,
    /// WordPress's permalinks end in a slash when its structure does.
    #[serde(skip)]
    pub trailing_slash: bool,
    /// Where category and tag archives' URLs start, such as `category`.
    #[serde(skip)]
    pub category_base: String,
    #[serde(skip)]
    pub tag_base: String,
    /// Yoast's settings, by name such as `seo_title_post`.
    #[serde(skip)]
    pub seo: HashMap<String, String>,
}

impl Site {
    pub async fn load() -> laravel::Result<Self> {
        let settings: HashMap<String, Value> = db::query!("SELECT * FROM settings")
            .select_as::<Setting>()
            .await?
            .into_iter()
            .map(|s| (s.key, s.value))
            .collect();
        let text = |key: &str| settings.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        let id = |key: &str| text(key).parse::<i64>().ok().filter(|id| *id > 0);
        let static_front = text("show_on_front") == "page";
        let home = text("home");
        let front_page_id = id("page_on_front").filter(|_| static_front);

        Ok(Self {
            name: text("blogname"),
            tagline: text("blogdescription"),
            menu: menu(front_page_id, text("permalink_structure").ends_with('/')).await?,
            front_page_id,
            posts_page_id: id("page_for_posts").filter(|_| static_front),
            uploads_url: format!("{}/wp-content/uploads", home.trim_end_matches('/')),
            trailing_slash: text("permalink_structure").ends_with('/'),
            category_base: base(&text("category_base"), "category"),
            tag_base: base(&text("tag_base"), "tag"),
            seo: settings
                .iter()
                .filter(|(key, _)| key.starts_with("seo_"))
                .filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_owned())))
                .collect(),
        })
    }

    /// The public URL path of an entry's path, such as `/about/team/`.
    pub fn url(&self, entry_id: i64, path: &str) -> String {
        if Some(entry_id) == self.front_page_id {
            return "/".to_owned();
        }
        let slash = if self.trailing_slash { "/" } else { "" };
        format!("/{path}{slash}")
    }

    pub fn media_url(&self, file: &str) -> String {
        format!("{}/{file}", self.uploads_url)
    }
}

/// A taxonomy's URL base from WordPress's permalink settings, or its default.
fn base(setting: &str, default: &str) -> String {
    match setting.trim_matches('/') {
        "" => default.to_owned(),
        base => base.to_owned(),
    }
}

/// The menu in the theme's `primary` location, else the first menu.
async fn menu(front_page_id: Option<i64>, trailing_slash: bool) -> laravel::Result<Vec<MenuItem>> {
    let rows: Vec<MenuRow> = db::query!(
        "SELECT i.id, i.parent_id, i.title, i.kind, i.url, i.target_id, e.path AS target_path, e.title AS target_title
         FROM menu_items i
         LEFT JOIN entries e ON i.kind = 'entry' AND e.id = i.target_id AND e.status = 'publish'
         WHERE i.menu_id = (SELECT id FROM menus ORDER BY CASE WHEN location = 'primary' THEN 0 ELSE 1 END, id LIMIT 1)
         ORDER BY i.position, i.id"
    )
    .select_as()
    .await?;

    let slash = if trailing_slash { "/" } else { "" };
    Ok(tree(&rows, None, front_page_id, slash))
}

fn tree(rows: &[MenuRow], parent: Option<i64>, front: Option<i64>, slash: &str) -> Vec<MenuItem> {
    rows.iter()
        .filter(|row| row.parent_id == parent)
        .filter_map(|row| {
            let url = match row.kind.as_str() {
                "entry" if row.target_id == front && front.is_some() => "/".to_owned(),
                "entry" => format!("/{}{slash}", row.target_path.as_deref()?),
                _ => row.url.clone()?,
            };
            // WordPress shows the entry's title when the item has none of its own.
            let title = Some(row.title.clone())
                .filter(|t| !t.is_empty())
                .or_else(|| row.target_title.clone())
                .unwrap_or_default();
            Some(MenuItem {
                title,
                url,
                children: tree(rows, Some(row.id), front, slash),
            })
        })
        .collect()
}
