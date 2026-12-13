//! The public site's content: entries, the site's settings and its menu.

pub mod blocks;
pub mod images;
pub mod pages;
pub mod render;
pub mod seo;

use std::collections::HashMap;

use laravel::db;
use laravel::time::tz::{Offset, TimeZone};
use laravel::time::{Timestamp, ZonedDateTime};
use serde::Serialize;
use serde_json::Value;

use crate::config::services::WordPress;

#[derive(db::FromRow, Serialize)]
pub struct Entry {
    pub id: i64,
    #[db(rename = "type")]
    pub kind: String,
    #[serde(skip)]
    pub status: String,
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
    /// The WordPress page template it was given, such as `page-no-title`.
    pub template: Option<String>,
    /// Custom fields by meta key, and whether the entry takes comments.
    #[serde(skip)]
    #[db(json)]
    pub fields: Value,
    #[serde(skip)]
    pub published_at: Option<Timestamp>,
}

impl Entry {
    /// Whether visitors may comment on the entry now, by its own setting and the site's.
    pub fn takes_comments(&self, site: &Site) -> bool {
        let rules = &site.comments;
        let open = self.fields.get("comment_status").and_then(Value::as_str) == Some("open");
        let too_old = match (rules.close_after_days, self.published_at) {
            (Some(days), Some(at)) => laravel::now().timestamp().as_second() - at.as_second() > days * 86_400,
            _ => false,
        };
        // Comments that need an account can't be posted on the cookieless public pages.
        self.status == "publish" && open && !too_old && !rules.registration
    }

    pub async fn published_at_path(path: &str) -> laravel::Result<Option<Self>> {
        db::query!(
            "SELECT id, type, status, path, title, content, author_id, featured_media_id, seo_title, seo_description,
                    seo_canonical, seo_noindex, template, fields, published_at
             FROM entries WHERE path = {path} AND status = 'publish'"
        )
        .select_one_as()
        .await
    }

    pub async fn published(id: i64) -> laravel::Result<Option<Self>> {
        db::query!(
            "SELECT id, type, status, path, title, content, author_id, featured_media_id, seo_title, seo_description,
                    seo_canonical, seo_noindex, template, fields, published_at
             FROM entries WHERE id = {id} AND status = 'publish'"
        )
        .select_one_as()
        .await
    }

    /// Every entry that answers on a public URL.
    /// An entry someone may share with a signed link: published or private, with a URL.
    pub async fn shareable(id: i64) -> laravel::Result<Option<Self>> {
        db::query!(
            "SELECT id, type, status, path, title, content, author_id, featured_media_id, seo_title, seo_description,
                    seo_canonical, seo_noindex, template, fields, published_at
             FROM entries WHERE id = {id} AND status IN ('publish', 'private') AND path IS NOT NULL"
        )
        .select_one_as()
        .await
    }

    pub async fn public() -> laravel::Result<Vec<Self>> {
        db::query!(
            "SELECT id, type, status, path, title, content, author_id, featured_media_id, seo_title, seo_description,
                    seo_canonical, seo_noindex, template, fields, published_at
             FROM entries WHERE status = 'publish' AND path IS NOT NULL ORDER BY id"
        )
        .select_as()
        .await
    }
}

/// A published post in a list of posts, such as an archive.
#[derive(db::FromRow)]
pub struct Listed {
    pub id: i64,
    pub path: Option<String>,
    pub title: String,
    pub published_at: Option<Timestamp>,
}

impl Listed {
    /// Every published post, newest first.
    pub async fn all() -> laravel::Result<Vec<Self>> {
        db::query!(
            "SELECT id, path, title, published_at FROM entries
             WHERE type = 'post' AND status = 'publish' AND path IS NOT NULL ORDER BY published_at DESC, id DESC"
        )
        .select_as()
        .await
    }
}

#[derive(db::FromRow)]
pub struct Media {
    pub id: i64,
    pub file: String,
    pub alt: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
    /// The resized copies WordPress or the CMS made of it, by size name.
    #[db(json)]
    pub sizes: Option<Value>,
}

/// An image as a layout shows it at full size, with the browser free to load a
/// smaller copy from `srcset`.
#[derive(Clone, Serialize)]
pub struct ShownImage {
    pub url: String,
    pub alt: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub srcset: Option<String>,
    pub sizes: Option<String>,
    /// Whether the browser should fetch it before anything else, as WordPress
    /// marks the first big image at the top of a page.
    pub priority: bool,
}

impl Media {
    pub fn sources(&self) -> Vec<images::Source> {
        images::sources(&self.file, self.width, self.height, self.sizes.as_ref())
    }

    /// The image at full size, as WordPress's featured images show it.
    pub fn shown(&self, site: &Site) -> ShownImage {
        let srcset = match (self.width, self.height) {
            (Some(w), Some(h)) => images::srcset(&self.sources(), &self.file, w, h, |file| site.media_url(file)),
            _ => None,
        };
        ShownImage {
            url: site.media_url(&self.file),
            alt: self.alt.clone(),
            width: self.width,
            height: self.height,
            sizes: srcset.as_ref().and(self.width).map(images::sizes),
            srcset,
            priority: false,
        }
    }

    /// The images attached to an entry, plus any others it names by ID.
    pub async fn for_entry(entry_id: i64, ids: &[i64]) -> laravel::Result<Vec<Self>> {
        let mut media: Vec<Self> =
            db::query!("SELECT id, file, alt, width, height, sizes FROM media WHERE entry_id = {entry_id} ORDER BY id")
                .select_as()
                .await?;
        for &id in ids {
            if media.iter().all(|m| m.id != id) {
                let found: Option<Self> =
                    db::query!("SELECT id, file, alt, width, height, sizes FROM media WHERE id = {id}")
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

/// A color in the site's palette: `has-{slug}-color` in content shows it.
#[derive(Clone, Serialize, serde::Deserialize)]
pub struct PaletteColor {
    pub slug: String,
    pub name: String,
    pub color: String,
    /// WordPress's own colors when the theme hides them from the editor; their classes still work.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

/// The imported palette, or WordPress's default one. Colors whose slug or value
/// couldn't be written safely into a stylesheet are left out.
fn palette(imported: Option<&Value>) -> Vec<PaletteColor> {
    let colors: Vec<PaletteColor> = match imported {
        Some(value) => serde_json::from_value(value.clone()).unwrap_or_default(),
        None => DEFAULT_PALETTE
            .iter()
            .map(|(slug, name, color)| PaletteColor {
                slug: (*slug).to_owned(),
                name: (*name).to_owned(),
                color: (*color).to_owned(),
                hidden: false,
            })
            .collect(),
    };
    colors
        .into_iter()
        .filter(|c| {
            !c.slug.is_empty()
                && c.slug.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
                && !c.color.is_empty()
                && !c.color.contains(['<', '>', '{', '}', ';', '"', '\\'])
        })
        .collect()
}

/// The palette WordPress gives every site, from its core `theme.json`.
const DEFAULT_PALETTE: &[(&str, &str, &str)] = &[
    ("black", "Black", "#000000"),
    ("cyan-bluish-gray", "Cyan bluish gray", "#abb8c3"),
    ("white", "White", "#ffffff"),
    ("pale-pink", "Pale pink", "#f78da7"),
    ("vivid-red", "Vivid red", "#cf2e2e"),
    ("luminous-vivid-orange", "Luminous vivid orange", "#ff6900"),
    ("luminous-vivid-amber", "Luminous vivid amber", "#fcb900"),
    ("light-green-cyan", "Light green cyan", "#7bdcb5"),
    ("vivid-green-cyan", "Vivid green cyan", "#00d084"),
    ("pale-cyan-blue", "Pale cyan blue", "#8ed1fc"),
    ("vivid-cyan-blue", "Vivid cyan blue", "#0693e3"),
    ("vivid-purple", "Vivid purple", "#9b51e0"),
];

/// The site-wide settings imported from WordPress, and its main menu.
#[derive(Serialize)]
pub struct Site {
    pub name: String,
    pub tagline: String,
    pub menu: Vec<MenuItem>,
    /// The color palette the block editor offers, whose classes content uses.
    pub palette: Vec<PaletteColor>,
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
    /// Where date archives' URLs start: empty, or such as `date/` when the
    /// permalink structure starts with the post ID.
    #[serde(skip)]
    pub date_base: String,
    /// Whether the site has pretty permalinks. Archives need them.
    #[serde(skip)]
    pub pretty: bool,
    #[serde(skip)]
    pub posts_per_page: usize,
    /// How deep comments nest: 1 when WordPress's threading is off.
    #[serde(skip)]
    pub comment_depth: usize,
    /// Whether comments show newest first.
    #[serde(skip)]
    pub comments_newest_first: bool,
    /// Who may comment, and which comments wait for a moderator.
    #[serde(skip)]
    pub comments: CommentRules,
    /// Where WordPress sends the site's notices, such as comments to moderate.
    #[serde(skip)]
    pub admin_email: String,
    /// The site's time zone, in which WordPress shows and groups dates.
    #[serde(skip)]
    pub timezone: TimeZone,
    /// Yoast's settings, by name such as `seo_title_post`.
    #[serde(skip)]
    pub seo: HashMap<String, String>,
    /// The sizes uploads get resized copies in, from WordPress's Media settings.
    #[serde(skip)]
    pub image_sizes: Vec<images::ImageSize>,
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
        let structure = text("permalink_structure");
        // WordPress puts a structure's static start, such as `blog/`, before
        // archive URLs too, and moves date archives under `date/` when the post ID
        // is among its first three tags, where a year would read as an ID.
        let front = structure[..structure.find('%').unwrap_or(0)].trim_start_matches('/');
        let tags: Vec<&str> = structure.split('%').skip(1).step_by(2).take(3).collect();
        let date_base = match tags.contains(&"post_id") {
            true => format!("{front}date/"),
            false => front.to_owned(),
        };

        Ok(Self {
            name: text("blogname"),
            tagline: text("blogdescription"),
            menu: menu(front_page_id, structure.ends_with('/')).await?,
            palette: palette(settings.get("color_palette")),
            front_page_id,
            posts_page_id: id("page_for_posts").filter(|_| static_front),
            uploads_url: uploads_url(&home).await?,
            trailing_slash: structure.ends_with('/'),
            category_base: base(&text("category_base"), front, "category"),
            tag_base: base(&text("tag_base"), front, "tag"),
            date_base,
            pretty: !structure.is_empty() && !structure.contains('?'),
            posts_per_page: text("posts_per_page").parse().ok().filter(|n| *n > 0).unwrap_or(10),
            // WordPress's defaults: threaded five deep, oldest first.
            comment_depth: match text("thread_comments").as_str() {
                "0" => 1,
                _ => text("thread_comments_depth")
                    .parse()
                    .ok()
                    .filter(|n| *n > 0)
                    .unwrap_or(5),
            },
            comments_newest_first: text("comment_order") == "desc",
            comments: CommentRules::new(&|key| settings.get(key).and_then(Value::as_str).map(str::to_owned)),
            admin_email: text("admin_email"),
            timezone: timezone(&text("timezone_string"), &text("gmt_offset")),
            image_sizes: images::ImageSize::for_site(&|key| {
                settings.get(key).and_then(Value::as_str).map(str::to_owned)
            }),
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

    /// The public URL of a path that isn't an entry's, such as an archive's `tag/news`.
    pub fn path_url(&self, path: &str) -> String {
        let slash = if self.trailing_slash { "/" } else { "" };
        format!("/{path}{slash}")
    }

    pub fn media_url(&self, file: &str) -> String {
        format!("{}/{file}", self.uploads_url)
    }

    /// A moment in the site's time zone.
    pub fn local(&self, at: Timestamp) -> ZonedDateTime {
        at.to_zoned_datetime(self.timezone.clone())
    }

    /// A moment as WordPress's `c` date format writes it, in the site's time zone,
    /// such as `2026-12-10T11:36:17+13:00`.
    pub fn iso8601(&self, at: Timestamp) -> String {
        self.local(at).strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
    }

    /// A date as the site shows it, such as `December 10, 2026`.
    pub fn date(&self, at: Timestamp) -> String {
        self.local(at).strftime("%B %-d, %Y").to_string()
    }
}

/// WordPress's discussion settings, with its defaults for the ones a site didn't send.
#[derive(Default)]
pub struct CommentRules {
    /// Every comment waits for a moderator.
    pub moderation: bool,
    /// A commenter's first comment waits; later ones under the same name and email don't.
    pub previously_approved: bool,
    /// Comments with more links than this wait.
    pub max_links: usize,
    /// Only logged-in users may comment.
    pub registration: bool,
    pub require_name_email: bool,
    /// Posts stop taking comments this many days after they're published.
    pub close_after_days: Option<i64>,
    /// Words that hold a comment for moderation, or mark it as spam.
    pub moderation_keys: Vec<String>,
    pub disallowed_keys: Vec<String>,
    /// Email the moderators about held comments, and authors about approved ones.
    pub notify_moderators: bool,
    pub notify_authors: bool,
}

impl CommentRules {
    fn new(setting: &dyn Fn(&str) -> Option<String>) -> Self {
        let flag = |key: &str, default: bool| setting(key).map_or(default, |value| value == "1");
        let words = |key: &str| {
            setting(key)
                .unwrap_or_default()
                .lines()
                .map(|word| word.trim().to_lowercase())
                .filter(|word| !word.is_empty())
                .collect()
        };
        Self {
            moderation: flag("comment_moderation", false),
            previously_approved: flag("comment_previously_approved", true),
            max_links: setting("comment_max_links").and_then(|n| n.parse().ok()).unwrap_or(2),
            registration: flag("comment_registration", false),
            require_name_email: flag("require_name_email", true),
            close_after_days: flag("close_comments_for_old_posts", false).then(|| {
                setting("close_comments_days_old")
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(14)
            }),
            moderation_keys: words("moderation_keys"),
            disallowed_keys: words("disallowed_keys"),
            notify_moderators: flag("moderation_notify", true),
            notify_authors: flag("comments_notify", true),
        }
    }
}

/// A taxonomy's URL base from WordPress's permalink settings. The default base
/// follows the structure's static start, and a custom one doesn't, as in WordPress.
/// Where media files are served from. While WordPress is imported it still holds
/// the files, so they stay on its uploads URL; after cutover they're on the media
/// disk, which on Laravel Cloud is a public bucket.
async fn uploads_url(home: &str) -> laravel::Result<String> {
    if laravel::config().section::<WordPress>().is_source() {
        return Ok(format!("{}/wp-content/uploads", home.trim_end_matches('/')));
    }
    let url = laravel::storage::disk(crate::http::handlers::media::DISK)?
        .url("_")
        .await?;
    Ok(url.trim_end_matches("/_").to_owned())
}

fn base(setting: &str, front: &str, default: &str) -> String {
    match setting.trim_matches('/') {
        "" => format!("{front}{default}"),
        base => base.to_owned(),
    }
}

/// A term's URL path, such as `category/news/local`. A child category's has its
/// parents' slugs too, as WordPress's does. `terms` holds each term's slug and parent.
pub fn term_path(base: &str, id: i64, terms: &HashMap<i64, (&str, Option<i64>)>) -> String {
    let mut path = Vec::new();
    let mut next = Some(id);
    while let Some((slug, parent)) = next.and_then(|id| terms.get(&id)).filter(|_| path.len() < 20) {
        path.push(*slug);
        next = *parent;
    }
    path.push(base);
    path.reverse();
    path.join("/")
}

/// WordPress's time zone: a named one, else its offset from UTC in hours.
fn timezone(name: &str, offset: &str) -> TimeZone {
    if let Ok(zone) = TimeZone::get(name) {
        return zone;
    }
    let hours: f64 = offset.parse().unwrap_or(0.0);
    Offset::from_seconds((hours * 3600.0).round() as i32)
        .map(TimeZone::fixed)
        .unwrap_or(TimeZone::UTC)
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
