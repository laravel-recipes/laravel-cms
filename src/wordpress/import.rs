//! Copies a WordPress site's content into the CMS's tables, keeping WordPress's
//! IDs so the import can run again and again while WordPress is still live.
//! Every write is an upsert by ID, and rows WordPress no longer has are deleted.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use laravel::db::{self, values};
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::{Map, Value};

use super::permalink::Permalinks;
use super::scan;
use super::snapshot::{Comment, Media, Menu, MenuItem, Redirect, Snapshot, Term, User, WpMeta, WpPost};
use super::unserialize::{Php, unserialize};

/// What an import did and what it couldn't handle: the worklist for porting a site.
#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub source: String,
    pub imported: BTreeMap<&'static str, usize>,
    /// Content types without a template in the CMS. Their entries are imported but have no URL.
    pub types_without_template: BTreeMap<String, usize>,
    /// WordPress's own internal types, such as block-theme templates, which aren't imported.
    pub skipped_types: BTreeMap<String, usize>,
    pub unknown_taxonomies: BTreeMap<String, usize>,
    /// Meta keys copied into `entries.fields` because no column maps them yet.
    pub unmapped_meta_keys: BTreeMap<String, usize>,
    /// Published entries WordPress protected with a password, imported as private.
    /// The CMS has no post passwords: share them with signed links, or give their readers accounts.
    pub password_protected: BTreeMap<i64, String>,
    pub blocks: BTreeMap<String, Usage>,
    pub shortcodes: BTreeMap<String, Usage>,
    pub plugins: Vec<PluginStatus>,
    pub notes: Vec<String>,
    /// Rows deleted here because WordPress no longer has them.
    pub removed: BTreeMap<&'static str, usize>,
}

#[derive(Debug, Default, Serialize)]
pub struct Usage {
    pub uses: usize,
    /// Whether the CMS's version 1 renders it natively.
    pub native: bool,
    pub entry_ids: BTreeSet<i64>,
}

#[derive(Debug, Serialize)]
pub struct PluginStatus {
    pub plugin: String,
    pub status: &'static str,
}

const PUBLIC_TYPES: &[&str] = &["post", "page"];
/// Types the CMS keeps without giving them pages: navigation blocks show the menus.
const STORED_TYPES: &[&str] = &["wp_navigation"];
const INTERNAL_TYPES: &[&str] = &[
    "wp_block",
    "wp_template",
    "wp_template_part",
    "wp_global_styles",
    "wp_font_family",
    "wp_font_face",
    "customize_changeset",
    "oembed_cache",
    "user_request",
    "custom_css",
];
const KNOWN_TAXONOMIES: &[&str] = &["category", "post_tag", "post_format"];
const INTERNAL_TAXONOMIES: &[&str] = &["wp_theme", "wp_template_part_area", "wp_pattern_category"];
const SETTINGS: &[&str] = &[
    "blogname",
    "blogdescription",
    "siteurl",
    "home",
    "admin_email",
    "show_on_front",
    "page_on_front",
    "page_for_posts",
    "permalink_structure",
    "category_base",
    "tag_base",
    "date_format",
    "time_format",
    "timezone_string",
    "gmt_offset",
    "start_of_week",
    "posts_per_page",
    "thread_comments",
    "thread_comments_depth",
    "comment_order",
    "comment_moderation",
    "comment_previously_approved",
    "comment_max_links",
    "comment_registration",
    "require_name_email",
    "close_comments_for_old_posts",
    "close_comments_days_old",
    "moderation_keys",
    "disallowed_keys",
    "comments_notify",
    "moderation_notify",
    "default_category",
    "blog_public",
    "site_icon",
    "WPLANG",
    // The sizes uploads get resized copies in, from WordPress's Media settings.
    "thumbnail_size_w",
    "thumbnail_size_h",
    "thumbnail_crop",
    "medium_size_w",
    "medium_size_h",
    "medium_large_size_w",
    "medium_large_size_h",
    "large_size_w",
    "large_size_h",
];
/// Plugins whose data the importer already maps.
const PORTED_PLUGINS: &[(&str, &str)] = &[
    ("wordpress-seo", "SEO fields imported"),
    ("redirection", "redirects imported"),
];

pub async fn run(snapshot: Snapshot) -> laravel::Result<Report> {
    let mut report = Report {
        source: snapshot.source.clone(),
        notes: snapshot.notes.clone(),
        ..Report::default()
    };
    import_settings(&snapshot.options, &snapshot.terms, &mut report).await?;
    import_users(&snapshot.users, &mut report).await?;

    let empty = Vec::new();
    let meta_of = |id: i64| snapshot.meta.get(&id).unwrap_or(&empty);
    let mut entries = Vec::new();
    let mut revisions = Vec::new();
    for post in &snapshot.posts {
        match post.post_type.as_str() {
            "revision" => revisions.push(post),
            t if INTERNAL_TYPES.contains(&t) => *report.skipped_types.entry(t.to_owned()).or_default() += 1,
            t => {
                if !PUBLIC_TYPES.contains(&t) && !STORED_TYPES.contains(&t) {
                    *report.types_without_template.entry(t.to_owned()).or_default() += 1;
                }
                entries.push(post);
            }
        }
    }

    import_entries(&entries, &meta_of, &Permalinks::new(&snapshot), &mut report).await?;
    let entry_ids: BTreeSet<i64> = entries.iter().map(|p| p.id).collect();
    import_revisions(&revisions, &entry_ids, &mut report).await?;
    import_media(&snapshot.media, &mut report).await?;
    import_terms(&snapshot.terms, &snapshot.entry_terms, &entry_ids, &mut report).await?;
    import_menus(&snapshot.menus, &snapshot.menu_items, &mut report).await?;
    import_comments(&snapshot.comments, &entry_ids, &mut report).await?;
    let redirect_ids = import_redirects(snapshot.redirects.as_deref(), &mut report).await?;
    report_plugins(&snapshot.active_plugins, &mut report);

    // While WordPress is live it owns the content, so a page deleted there
    // must stop being served here too.
    prune("entries", &entry_ids, &mut report).await?;
    // The import writes rows directly, so a search engine with its own index
    // hears about them here. The `database` engine reads the table and skips this.
    laravel::search::sync(crate::models::Entry::query()).await?;
    prune("media", &snapshot.media.iter().map(|m| m.id).collect(), &mut report).await?;
    prune(
        "menu_items",
        &snapshot.menu_items.iter().map(|i| i.id).collect(),
        &mut report,
    )
    .await?;
    if let Some(ids) = redirect_ids {
        prune("redirects", &ids, &mut report).await?;
    }

    resume_ids().await?;

    let old_slugs = snapshot
        .meta
        .values()
        .filter(|meta| meta.iter().any(|m| m.meta_key == "_wp_old_slug"))
        .count();
    if old_slugs > 0 {
        report.notes.push(format!(
            "{old_slugs} entries have old slugs that WordPress redirects; those redirects aren't imported yet"
        ));
    }

    Ok(report)
}

async fn import_settings(
    options: &HashMap<String, String>,
    terms: &[Term],
    report: &mut Report,
) -> laravel::Result<()> {
    // WordPress names the default category by its term ID, and the CMS keys terms by
    // `term_taxonomy_id`, so it's stored as that; a category that no longer exists is stored
    // empty, and posts saved with no category then get none, as in WordPress.
    let default_category = |term_id: &str| {
        terms
            .iter()
            .find(|t| t.taxonomy == "category" && t.term_id.to_string() == term_id)
            .map(|t| t.id.to_string())
            .unwrap_or_default()
    };
    let mut rows: Vec<_> = SETTINGS
        .iter()
        .filter_map(|key| {
            options.get(*key).map(|value| match *key {
                "default_category" => values! { key: *key, value: Value::from(default_category(value)) },
                _ => values! { key: *key, value: Value::from(value.as_str()) },
            })
        })
        .collect();
    // Yoast's separator and default templates, which entries' SEO titles use.
    let titles = options.get("wpseo_titles").and_then(|titles| unserialize(titles));
    for (yoast, key) in [
        ("separator", "seo_separator"),
        ("title-post", "seo_title_post"),
        ("title-page", "seo_title_page"),
        ("metadesc-post", "seo_description_post"),
        ("metadesc-page", "seo_description_page"),
        ("title-tax-category", "seo_title_category"),
        ("title-tax-post_tag", "seo_title_post_tag"),
        ("title-archive-wpseo", "seo_title_date"),
        ("title-search-wpseo", "seo_title_search"),
        ("metadesc-tax-category", "seo_description_category"),
        ("metadesc-tax-post_tag", "seo_description_post_tag"),
        ("metadesc-archive-wpseo", "seo_description_date"),
    ] {
        if let Some(value) = titles.as_ref().and_then(|t| t.get(yoast)).and_then(Php::as_str) {
            rows.push(values! { key: key, value: Value::from(value) });
        }
    }
    // The block editor's palette, which only the companion plugin can see; without it the site keeps WordPress's default.
    if let Some(palette) = options
        .get("color_palette")
        .and_then(|palette| serde_json::from_str::<Value>(palette).ok())
        .filter(Value::is_array)
    {
        rows.push(values! { key: "color_palette", value: palette });
    } else {
        report.notes.push(
            "The theme's color palette needs the companion plugin; pages style WordPress's default palette".to_owned(),
        );
    }
    report.imported.insert("settings", rows.len());
    if !rows.is_empty() {
        db::table("settings").upsert(rows, ["key"], ["value"]).await?;
    }
    Ok(())
}

/// WordPress hashes go in `legacy_password`, and `password` is left to the CMS, so a
/// user who has logged in here keeps their Laravel hash. Users whose hash the reader
/// couldn't see keep the legacy hash they have, and new ones get none, so they set a
/// password by email.
async fn import_users(users: &[User], report: &mut Report) -> laravel::Result<()> {
    report.imported.insert("users", users.len());
    let (with_hash, without_hash): (Vec<&User>, Vec<&User>) = users.iter().partition(|u| u.password.is_some());
    for (users, update) in [
        (
            with_hash,
            &[
                "login",
                "name",
                "email",
                "legacy_password",
                "role",
                "created_at",
                "updated_at",
            ][..],
        ),
        (
            without_hash,
            &["login", "name", "email", "role", "created_at", "updated_at"][..],
        ),
    ] {
        for chunk in users.chunks(200) {
            let rows: Vec<_> = chunk
                .iter()
                .map(|u| {
                    // The user model needs a date, and old accounts can have WordPress's zero date.
                    let registered = datetime(&u.registered).unwrap_or(Timestamp::UNIX_EPOCH);
                    values! {
                        id: u.id, login: u.login.as_str(), name: u.name.as_str(),
                        // Users log in by email, and Postgres compares case-sensitively.
                        email: u.email.to_lowercase(), password: "",
                        legacy_password: u.password.as_deref(), role: u.role.as_str(),
                        created_at: registered, updated_at: registered,
                    }
                })
                .collect();
            db::table("users").upsert(rows, ["id"], update.to_vec()).await?;
        }
    }
    Ok(())
}

async fn import_entries<'a>(
    entries: &[&WpPost],
    meta_of: &impl Fn(i64) -> &'a Vec<WpMeta>,
    permalinks: &Permalinks<'_>,
    report: &mut Report,
) -> laravel::Result<()> {
    let paths = paths(entries, permalinks, report);
    let mut rows = Vec::new();
    for post in entries {
        let mut seo_title = None;
        let mut seo_description = None;
        let mut seo_canonical = None;
        let mut seo_noindex = false;
        let mut template = None;
        let mut featured = None;
        let mut fields = Map::new();
        for meta in meta_of(post.id) {
            let value = meta.meta_value.as_str();
            match meta.meta_key.as_str() {
                "_thumbnail_id" => featured = value.parse::<i64>().ok(),
                "_wp_page_template" => template = Some(value.to_owned()).filter(|t| !t.is_empty() && t != "default"),
                "_yoast_wpseo_title" => seo_title = Some(value.to_owned()),
                "_yoast_wpseo_metadesc" => seo_description = Some(value.to_owned()),
                "_yoast_wpseo_canonical" => seo_canonical = Some(value.to_owned()),
                "_yoast_wpseo_meta-robots-noindex" => seo_noindex = value == "1",
                key if is_bookkeeping(key) => {}
                key => {
                    *report.unmapped_meta_keys.entry(key.to_owned()).or_default() += 1;
                    add_field(&mut fields, key, value);
                }
            }
        }

        // Whether the entry takes comments has no column yet, so it's kept with the fields.
        if !post.comment_status.is_empty() {
            fields.insert("comment_status".to_owned(), Value::from(post.comment_status.as_str()));
        }

        // Other types' content isn't a page body. Contact Form 7, for one, stores
        // its form template there, whose `[your-name]` tags look like shortcodes.
        if post.post_status != "trash" && PUBLIC_TYPES.contains(&post.post_type.as_str()) {
            for block in scan::blocks(&post.post_content) {
                let native = scan::CORE_BLOCKS.contains(&block.as_str());
                record(&mut report.blocks, block, native, post.id);
            }
            for shortcode in scan::shortcodes(&post.post_content) {
                let native = scan::CORE_SHORTCODES.contains(&shortcode.as_str());
                record(&mut report.shortcodes, shortcode, native, post.id);
            }
        }

        // A post password lets anyone who has it read the post, which the CMS
        // replaces with logged-in access and signed links, so the post stays private.
        let status = if post.post_status == "publish" && !post.post_password.is_empty() {
            report.password_protected.insert(post.id, post.post_title.clone());
            "private"
        } else {
            post.post_status.as_str()
        };
        let published = datetime(&post.post_date_gmt);
        let modified = datetime(&post.post_modified_gmt);
        rows.push(values! {
            id: post.id,
            "type": post.post_type.as_str(),
            status: status,
            slug: post.post_name.as_str(),
            path: paths.get(&post.id).cloned(),
            title: post.post_title.as_str(),
            content: post.post_content.as_str(),
            excerpt: post.post_excerpt.as_str(),
            author_id: nonzero(post.post_author),
            parent_id: nonzero(post.post_parent),
            menu_order: post.menu_order,
            template: template,
            featured_media_id: featured,
            seo_title: seo_title,
            seo_description: seo_description,
            seo_canonical: seo_canonical,
            seo_noindex: seo_noindex,
            fields: Value::Object(fields),
            published_at: published,
            created_at: published.or(modified),
            updated_at: modified,
        });
    }
    report.imported.insert("entries", rows.len());
    for chunk in chunked(rows) {
        db::table("entries")
            .upsert(
                chunk,
                ["id"],
                [
                    "type",
                    "status",
                    "slug",
                    "path",
                    "title",
                    "content",
                    "excerpt",
                    "author_id",
                    "parent_id",
                    "menu_order",
                    "template",
                    "featured_media_id",
                    "seo_title",
                    "seo_description",
                    "seo_canonical",
                    "seo_noindex",
                    "fields",
                    "published_at",
                    "created_at",
                    "updated_at",
                ],
            )
            .await?;
    }
    Ok(())
}

/// The URL path of each public entry, as WordPress would answer it: a page's
/// parents' slugs then its own, and a post's permalink.
fn paths(entries: &[&WpPost], permalinks: &Permalinks<'_>, report: &mut Report) -> HashMap<i64, String> {
    let public = |p: &WpPost| matches!(p.post_status.as_str(), "publish" | "private" | "future");
    let pages: HashMap<i64, &WpPost> = entries
        .iter()
        .filter(|p| p.post_type == "page")
        .map(|p| (p.id, *p))
        .collect();
    let mut paths = HashMap::new();
    let mut without_path = 0;
    // Under plain permalinks WordPress answers posts and pages by ID, slug or not.
    let plain = !permalinks.has_structure();
    for post in entries.iter().filter(|p| public(p)) {
        match post.post_type.as_str() {
            "post" if plain => {
                paths.insert(post.id, format!("?p={}", post.id));
            }
            "page" if plain => {
                paths.insert(post.id, format!("?page_id={}", post.id));
            }
            _ if post.post_name.is_empty() => {}
            "page" => {
                let mut slugs = vec![post.post_name.as_str()];
                let mut parent = post.post_parent;
                while let Some(page) = pages.get(&parent).filter(|_| slugs.len() < 20) {
                    slugs.push(&page.post_name);
                    parent = page.post_parent;
                }
                slugs.reverse();
                paths.insert(post.id, slugs.join("/"));
            }
            "post" => match permalinks.post(post) {
                Some(path) => {
                    paths.insert(post.id, path);
                }
                None => without_path += 1,
            },
            _ => {}
        }
    }
    if without_path > 0 {
        report.notes.push(format!(
            "{without_path} posts have no path: their permalinks use a tag the importer doesn't know"
        ));
    }
    paths
}

/// Meta WordPress keeps for itself, or that the importer reads elsewhere.
fn is_bookkeeping(key: &str) -> bool {
    matches!(
        key,
        "_edit_lock" | "_edit_last" | "_wp_old_slug" | "_wp_old_date" | "_wp_trash_meta_status"
            | "_wp_trash_meta_time" | "_wp_desired_post_slug" | "_encloseme" | "_pingme"
            | "_wp_attached_file" | "_wp_attachment_metadata" | "_wp_attachment_image_alt"
    ) || key.starts_with("_menu_item_")
        // Yoast's readability and keyword scores, which only its admin shows.
        || key.starts_with("_yoast_wpseo_")
}

fn add_field(fields: &mut Map<String, Value>, key: &str, value: &str) {
    let value = Value::from(value);
    match fields.get_mut(key) {
        Some(Value::Array(values)) => values.push(value),
        Some(first) => *first = Value::Array(vec![first.take(), value]),
        None => {
            fields.insert(key.to_owned(), value);
        }
    }
}

fn record(usages: &mut BTreeMap<String, Usage>, name: String, native: bool, entry_id: i64) {
    let usage = usages.entry(name).or_default();
    usage.uses += 1;
    usage.native = native;
    usage.entry_ids.insert(entry_id);
}

async fn import_revisions(
    revisions: &[&WpPost],
    entry_ids: &BTreeSet<i64>,
    report: &mut Report,
) -> laravel::Result<()> {
    // WordPress keeps each user's autosave as a revision named `{parent}-autosave-v1`, as
    // `wp_is_post_autosave` tells them apart. They're unsaved typing, not saved versions, so
    // they aren't kept, and ones an earlier import brought in go.
    let (autosaves, revisions): (Vec<&&WpPost>, Vec<&&WpPost>) = revisions
        .iter()
        .partition(|r| r.post_name.contains(&format!("{}-autosave", r.post_parent)));
    let autosave_ids: Vec<i64> = autosaves.iter().map(|r| r.id).collect();
    if !autosave_ids.is_empty() {
        db::table("entry_revisions")
            .filter(db::col("id").is_in(&autosave_ids))
            .delete()
            .await?;
    }
    let rows: Vec<_> = revisions
        .iter()
        .filter(|r| entry_ids.contains(&r.post_parent))
        .map(|r| {
            values! {
                id: r.id, entry_id: r.post_parent, author_id: nonzero(r.post_author),
                title: r.post_title.as_str(), content: r.post_content.as_str(), excerpt: r.post_excerpt.as_str(),
                created_at: datetime(&r.post_modified_gmt),
            }
        })
        .collect();
    report.imported.insert("revisions", rows.len());
    for chunk in chunked(rows) {
        db::table("entry_revisions")
            .upsert(
                chunk,
                ["id"],
                ["entry_id", "author_id", "title", "content", "excerpt", "created_at"],
            )
            .await?;
    }
    Ok(())
}

async fn import_media(media: &[Media], report: &mut Report) -> laravel::Result<()> {
    let rows: Vec<_> = media
        .iter()
        .map(|m| {
            values! {
                id: m.id, slug: m.slug.as_str(), title: m.title.as_str(), file: m.file.as_str(),
                mime_type: m.mime_type.as_str(), alt: m.alt.as_str(), caption: m.caption.as_str(),
                description: m.description.as_str(), width: m.width, height: m.height,
                sizes: serde_json::Value::Object(m.sizes.clone()),
                author_id: nonzero(m.author_id), entry_id: nonzero(m.parent_id),
                created_at: datetime(&m.date_gmt), updated_at: datetime(&m.modified_gmt),
            }
        })
        .collect();
    report.imported.insert("media", rows.len());
    for chunk in chunked(rows) {
        db::table("media")
            .upsert(
                chunk,
                ["id"],
                [
                    "slug",
                    "title",
                    "file",
                    "mime_type",
                    "alt",
                    "caption",
                    "description",
                    "width",
                    "height",
                    "sizes",
                    "author_id",
                    "entry_id",
                    "created_at",
                    "updated_at",
                ],
            )
            .await?;
    }
    Ok(())
}

async fn import_terms(
    terms: &[Term],
    entry_terms: &[(i64, i64, i64)],
    entry_ids: &BTreeSet<i64>,
    report: &mut Report,
) -> laravel::Result<()> {
    // A term's parent is a term_id; the CMS keys terms by term_taxonomy_id.
    let by_term: HashMap<(i64, &str), i64> = terms.iter().map(|t| ((t.term_id, t.taxonomy.as_str()), t.id)).collect();

    let mut imported = BTreeSet::new();
    let mut rows = Vec::new();
    for term in terms {
        if INTERNAL_TAXONOMIES.contains(&term.taxonomy.as_str()) {
            continue;
        }
        if !KNOWN_TAXONOMIES.contains(&term.taxonomy.as_str()) {
            *report.unknown_taxonomies.entry(term.taxonomy.clone()).or_default() += 1;
        }
        imported.insert(term.id);
        rows.push(values! {
            id: term.id, taxonomy: term.taxonomy.as_str(), name: term.name.as_str(), slug: term.slug.as_str(),
            description: term.description.as_str(),
            parent_id: by_term.get(&(term.parent, term.taxonomy.as_str())).copied(),
        });
    }
    report.imported.insert("terms", rows.len());
    for chunk in chunked(rows) {
        db::table("terms")
            .upsert(chunk, ["id"], ["taxonomy", "name", "slug", "description", "parent_id"])
            .await?;
    }

    let links: Vec<_> = entry_terms
        .iter()
        .filter(|(entry, term, _)| entry_ids.contains(entry) && imported.contains(term))
        .map(|(entry, term, position)| values! { entry_id: *entry, term_id: *term, position: *position })
        .collect();
    report.imported.insert("entry_terms", links.len());
    for chunk in chunked(links) {
        db::table("entry_terms")
            .upsert(chunk, ["entry_id", "term_id"], ["position"])
            .await?;
    }
    Ok(())
}

async fn import_menus(menus: &[Menu], items: &[MenuItem], report: &mut Report) -> laravel::Result<()> {
    let rows: Vec<_> = menus
        .iter()
        .map(|m| values! { id: m.id, name: m.name.as_str(), slug: m.slug.as_str(), location: m.location.as_deref() })
        .collect();
    report.imported.insert("menus", rows.len());
    for chunk in chunked(rows) {
        db::table("menus")
            .upsert(chunk, ["id"], ["name", "slug", "location"])
            .await?;
    }

    let rows: Vec<_> = items
        .iter()
        .map(|i| {
            values! {
                id: i.id, menu_id: i.menu_id, parent_id: nonzero(i.parent_id), position: i.position,
                title: i.title.as_str(), kind: i.kind, target_id: i.target_id, url: i.url.as_deref(),
            }
        })
        .collect();
    report.imported.insert("menu_items", rows.len());
    for chunk in chunked(rows) {
        db::table("menu_items")
            .upsert(
                chunk,
                ["id"],
                ["menu_id", "parent_id", "position", "title", "kind", "target_id", "url"],
            )
            .await?;
    }
    Ok(())
}

async fn import_comments(comments: &[Comment], entry_ids: &BTreeSet<i64>, report: &mut Report) -> laravel::Result<()> {
    let rows: Vec<_> = comments
        .iter()
        .filter(|c| entry_ids.contains(&c.entry_id))
        .map(|c| {
            values! {
                id: c.id, entry_id: c.entry_id, parent_id: nonzero(c.parent_id), user_id: nonzero(c.user_id),
                author_name: c.author_name.as_str(), author_email: c.author_email.as_str(),
                author_url: c.author_url.as_str(), content: c.content.as_str(), status: c.status.as_str(),
                "type": c.kind.as_str(), created_at: datetime(&c.date_gmt),
            }
        })
        .collect();
    report.imported.insert("comments", rows.len());
    // Comments posted on the CMS take IDs from here, so a WordPress comment this
    // high would overwrite one.
    let first = crate::http::handlers::comments::FIRST_ID;
    if comments.iter().any(|c| c.id >= first) {
        report.notes.push(format!(
            "WordPress has comment IDs from {first} up, where comments posted on the CMS start; they may overwrite each other"
        ));
    }
    for chunk in chunked(rows) {
        db::table("comments")
            .upsert(
                chunk,
                ["id"],
                [
                    "entry_id",
                    "parent_id",
                    "user_id",
                    "author_name",
                    "author_email",
                    "author_url",
                    "content",
                    "status",
                    "type",
                    "created_at",
                ],
            )
            .await?;
    }
    Ok(())
}

/// Redirects from the Redirection plugin, when it's installed. Only plain
/// URL-to-URL redirects map; the rest are listed in the report.
async fn import_redirects(
    redirects: Option<&[Redirect]>,
    report: &mut Report,
) -> laravel::Result<Option<BTreeSet<i64>>> {
    let Some(redirects) = redirects else {
        return Ok(None);
    };
    let (mapped, skipped): (Vec<&Redirect>, Vec<&Redirect>) = redirects
        .iter()
        .partition(|r| r.action_type == "url" && r.match_type == "url");
    if !skipped.is_empty() {
        report.notes.push(format!(
            "{} Redirection rules use conditions the CMS can't map yet and weren't imported",
            skipped.len()
        ));
    }
    let rows: Vec<_> = mapped
        .iter()
        .map(|r| {
            values! {
                id: r.id, source: r.source.as_str(), target: r.target.as_str(), status_code: r.status_code,
                regex: r.regex, enabled: r.enabled,
            }
        })
        .collect();
    report.imported.insert("redirects", rows.len());
    for chunk in chunked(rows) {
        db::table("redirects")
            .upsert(chunk, ["id"], ["source", "target", "status_code", "regex", "enabled"])
            .await?;
    }
    Ok(Some(mapped.iter().map(|r| r.id).collect()))
}

fn report_plugins(active: &[String], report: &mut Report) {
    for slug in active {
        let status = PORTED_PLUGINS
            .iter()
            .find(|(p, _)| p == slug)
            .map(|(_, s)| *s)
            .unwrap_or("not ported");
        report.plugins.push(PluginStatus {
            plugin: slug.clone(),
            status,
        });
    }
}

#[derive(db::FromRow)]
struct Id {
    id: i64,
}

/// Deletes the rows of `table` whose WordPress IDs aren't in `kept`.
async fn prune(table: &'static str, kept: &BTreeSet<i64>, report: &mut Report) -> laravel::Result<()> {
    let stale: Vec<i64> = db::table(table)
        .select(["id"])
        .get::<Id>()
        .await?
        .into_iter()
        .map(|row| row.id)
        .filter(|id| !kept.contains(id))
        .collect();
    if table == "entries" {
        // Deleting through the model takes the entries out of the search index too.
        crate::models::Entry::destroy(stale.iter().copied()).await?;
    } else {
        for id in &stale {
            db::table(table).filter(db::col("id").eq(*id)).delete().await?;
        }
    }
    if !stale.is_empty() {
        report.removed.insert(table, stale.len());
    }
    Ok(())
}

/// Rows the import writes keep WordPress's IDs, which Postgres's ID sequences don't
/// see, so they're moved past the highest ID. Then rows the CMS creates itself, such
/// as comments, get new IDs. MySQL moves its auto-increment counters itself.
async fn resume_ids() -> laravel::Result<()> {
    if db::default_connection()?.driver() != db::Driver::Postgres {
        return Ok(());
    }
    db::query!(
        "SELECT setval(pg_get_serial_sequence('users', 'id'), COALESCE(MAX(id), 0) + 1, false) FROM users;
         SELECT setval(pg_get_serial_sequence('entries', 'id'), COALESCE(MAX(id), 0) + 1, false) FROM entries;
         SELECT setval(pg_get_serial_sequence('entry_revisions', 'id'), COALESCE(MAX(id), 0) + 1, false) FROM entry_revisions;
         SELECT setval(pg_get_serial_sequence('media', 'id'), COALESCE(MAX(id), 0) + 1, false) FROM media;
         SELECT setval(pg_get_serial_sequence('terms', 'id'), COALESCE(MAX(id), 0) + 1, false) FROM terms;
         SELECT setval(pg_get_serial_sequence('menus', 'id'), COALESCE(MAX(id), 0) + 1, false) FROM menus;
         SELECT setval(pg_get_serial_sequence('menu_items', 'id'), COALESCE(MAX(id), 0) + 1, false) FROM menu_items;
         SELECT setval(pg_get_serial_sequence('comments', 'id'), COALESCE(MAX(id), 0) + 1, false) FROM comments;
         SELECT setval(pg_get_serial_sequence('redirects', 'id'), COALESCE(MAX(id), 0) + 1, false) FROM redirects;"
    )
    .unprepared()
    .await?;
    Ok(())
}

/// A WordPress DATETIME, which its `_gmt` columns hold in UTC, or None for its zero date.
fn datetime(value: &str) -> Option<Timestamp> {
    if value.is_empty() || value.starts_with("0000-00-00") {
        return None;
    }
    format!("{}Z", value.replace(' ', "T")).parse().ok()
}

fn nonzero(id: i64) -> Option<i64> {
    (id > 0).then_some(id)
}

/// Keeps each upsert well under MySQL's 65,535 bound parameters.
fn chunked<T>(rows: Vec<T>) -> impl Iterator<Item = Vec<T>> {
    let mut rows = rows.into_iter().peekable();
    std::iter::from_fn(move || rows.peek().is_some().then(|| rows.by_ref().take(200).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn treats_wordpress_zero_dates_as_missing() {
        assert_eq!(datetime("0000-00-00 00:00:00"), None);
        assert_eq!(datetime("2026-12-09 11:19:21"), "2026-12-09T11:19:21Z".parse().ok());
    }

    #[test]
    fn keeps_repeated_meta_values() {
        let mut fields = Map::new();
        add_field(&mut fields, "color", "red");
        add_field(&mut fields, "color", "blue");
        add_field(&mut fields, "color", "green");
        assert_eq!(fields["color"], serde_json::json!(["red", "blue", "green"]));
    }
}
