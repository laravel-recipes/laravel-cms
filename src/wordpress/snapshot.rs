//! One WordPress site's content, as the importer needs it. The database reader
//! and the REST reader both produce a `Snapshot`, so the importer writes the
//! same rows whichever way the site was read.

use std::collections::HashMap;

use laravel::db;

#[derive(Default)]
pub struct Snapshot {
    /// The site's URL, for the report.
    pub source: String,
    /// WordPress options by name, such as `blogname` or `permalink_structure`.
    pub options: HashMap<String, String>,
    pub users: Vec<User>,
    /// Entries of every type, and their revisions.
    pub posts: Vec<WpPost>,
    pub meta: HashMap<i64, Vec<WpMeta>>,
    pub media: Vec<Media>,
    pub terms: Vec<Term>,
    /// Entry ID, term ID (WordPress's `term_taxonomy_id`) and position.
    pub entry_terms: Vec<(i64, i64, i64)>,
    pub menus: Vec<Menu>,
    pub menu_items: Vec<MenuItem>,
    pub comments: Vec<Comment>,
    /// The Redirection plugin's rules, or `None` when it isn't installed.
    pub redirects: Option<Vec<Redirect>>,
    /// Active plugins' slugs, such as `wordpress-seo`.
    pub active_plugins: Vec<String>,
    /// What the reader couldn't see, for the report.
    pub notes: Vec<String>,
}

pub struct User {
    pub id: i64,
    pub login: String,
    pub name: String,
    pub email: String,
    /// The URL-safe name WordPress puts in author permalinks.
    pub nicename: String,
    /// WordPress's password hash, when the reader can see it.
    pub password: Option<String>,
    /// Dates are WordPress's UTC `YYYY-MM-DD HH:MM:SS`, or empty.
    pub registered: String,
    pub role: String,
}

#[derive(db::FromRow, Default)]
pub struct WpPost {
    pub id: i64,
    pub post_type: String,
    pub post_status: String,
    pub post_name: String,
    pub post_title: String,
    pub post_content: String,
    pub post_excerpt: String,
    /// The password visitors must enter to read the post, or empty.
    pub post_password: String,
    pub post_author: i64,
    pub post_parent: i64,
    pub menu_order: i64,
    pub post_mime_type: String,
    pub post_date_gmt: String,
    /// The date in the site's time zone, which permalinks use.
    pub post_date: String,
    /// The post's permalink with `%postname%` left in, when the reader sees it.
    pub permalink_template: Option<String>,
    pub post_modified_gmt: String,
    /// `open` or `closed`: whether the post takes new comments.
    pub comment_status: String,
}

#[derive(db::FromRow)]
pub struct WpMeta {
    pub object_id: i64,
    pub meta_key: String,
    pub meta_value: String,
}

pub struct Media {
    pub id: i64,
    pub slug: String,
    pub title: String,
    /// Relative to the uploads directory, such as `2026/12/boiler.jpg`.
    pub file: String,
    pub mime_type: String,
    pub alt: String,
    pub caption: String,
    pub description: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
    /// The resized copies WordPress made, by size name, each with its `file`
    /// (beside the original), `width`, `height` and `mime_type`.
    pub sizes: serde_json::Map<String, serde_json::Value>,
    pub author_id: i64,
    pub parent_id: i64,
    pub date_gmt: String,
    pub modified_gmt: String,
}

pub struct Term {
    /// WordPress's `term_taxonomy_id`, which the CMS keys terms by.
    pub id: i64,
    pub term_id: i64,
    pub taxonomy: String,
    pub name: String,
    pub slug: String,
    pub description: String,
    /// The parent's `term_id`, or 0.
    pub parent: i64,
}

pub struct Menu {
    pub id: i64,
    pub name: String,
    pub slug: String,
    /// The theme location it's assigned to, such as `primary`.
    pub location: Option<String>,
}

pub struct MenuItem {
    pub id: i64,
    pub menu_id: i64,
    pub parent_id: i64,
    pub position: i64,
    pub title: String,
    /// `entry`, `term` or `custom`.
    pub kind: &'static str,
    pub target_id: Option<i64>,
    /// A custom link's URL. Links to entries and terms have none.
    pub url: Option<String>,
}

pub struct Comment {
    pub id: i64,
    pub entry_id: i64,
    pub parent_id: i64,
    pub user_id: i64,
    pub author_name: String,
    pub author_email: String,
    pub author_url: String,
    pub content: String,
    /// `approved`, `pending`, `spam` or `trash`.
    pub status: String,
    pub kind: String,
    pub date_gmt: String,
}

pub struct Redirect {
    pub id: i64,
    pub source: String,
    pub target: String,
    pub status_code: i64,
    /// Only `url` actions that match on the `url` map to the CMS's redirects.
    pub action_type: String,
    pub match_type: String,
    pub regex: bool,
    pub enabled: bool,
}

/// The role WordPress maps a menu item's `type` to in the CMS.
pub fn menu_item_kind(wordpress_type: &str) -> &'static str {
    match wordpress_type {
        "post_type" => "entry",
        "taxonomy" => "term",
        _ => "custom",
    }
}
