//! Copies a WordPress site's content into the CMS's tables, keeping WordPress's
//! IDs so the import can run again and again while WordPress is still live.
//! Every write is an upsert by ID. Rows deleted in WordPress aren't deleted here.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use laravel::db::sqlx::AssertSqlSafe;
use laravel::db::{self, AnyConnection, values};
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::{Map, Value};

use super::scan;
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
const INTERNAL_TYPES: &[&str] = &[
    "wp_block",
    "wp_template",
    "wp_template_part",
    "wp_global_styles",
    "wp_navigation",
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
    "default_category",
    "blog_public",
    "site_icon",
    "WPLANG",
];
/// Plugins whose data the importer already maps.
const PORTED_PLUGINS: &[(&str, &str)] = &[
    ("wordpress-seo", "SEO fields imported"),
    ("redirection", "redirects imported"),
];

#[derive(db::FromRow)]
struct WpPost {
    id: i64,
    post_type: String,
    post_status: String,
    post_name: String,
    post_title: String,
    post_content: String,
    post_excerpt: String,
    post_author: i64,
    post_parent: i64,
    menu_order: i64,
    post_mime_type: String,
    post_date_gmt: String,
    post_modified_gmt: String,
}

#[derive(db::FromRow)]
struct WpMeta {
    object_id: i64,
    meta_key: String,
    meta_value: String,
}

pub async fn run(prefix: &str) -> laravel::Result<Report> {
    if prefix.is_empty() || !prefix.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(laravel::Error::msg(format!(
            "`{prefix}` isn't a WordPress table prefix"
        )));
    }
    let wp = db::connection("wordpress")?;
    let source = Source {
        wp,
        prefix: prefix.to_owned(),
    };
    let mut report = Report::default();

    let options = source.options().await?;
    report.source = options.get("siteurl").cloned().unwrap_or_default();
    import_settings(&options, &mut report).await?;
    import_users(&source, &mut report).await?;

    let posts = source.posts().await?;
    let meta = source.post_meta().await?;
    let empty = Vec::new();
    let meta_of = |id: i64| meta.get(&id).unwrap_or(&empty);

    let mut entries = Vec::new();
    let mut revisions = Vec::new();
    let mut attachments = Vec::new();
    let mut menu_items = Vec::new();
    for post in &posts {
        match post.post_type.as_str() {
            "attachment" => attachments.push(post),
            "revision" => revisions.push(post),
            "nav_menu_item" => menu_items.push(post),
            t if INTERNAL_TYPES.contains(&t) => *report.skipped_types.entry(t.to_owned()).or_default() += 1,
            t => {
                if !PUBLIC_TYPES.contains(&t) {
                    *report.types_without_template.entry(t.to_owned()).or_default() += 1;
                }
                entries.push(post);
            }
        }
    }

    import_entries(&entries, &meta_of, &options, &mut report).await?;
    let entry_ids: BTreeSet<i64> = entries.iter().map(|p| p.id).collect();
    import_revisions(&revisions, &entry_ids, &mut report).await?;
    import_media(&attachments, &meta_of, &mut report).await?;
    import_terms(&source, &entry_ids, &mut report).await?;
    import_menus(&source, &menu_items, &meta_of, &options, &mut report).await?;
    import_comments(&source, &entry_ids, &mut report).await?;
    let redirect_ids = import_redirects(&source, &mut report).await?;
    report_plugins(&options, &mut report);

    // While WordPress is live it owns the content, so a page deleted there
    // must stop being served here too.
    let attachment_ids = attachments.iter().map(|p| p.id).collect();
    let menu_item_ids = menu_items
        .iter()
        .filter(|p| p.post_status == "publish")
        .map(|p| p.id)
        .collect();
    prune("entries", &entry_ids, &mut report).await?;
    prune("media", &attachment_ids, &mut report).await?;
    prune("menu_items", &menu_item_ids, &mut report).await?;
    if let Some(ids) = redirect_ids {
        prune("redirects", &ids, &mut report).await?;
    }

    let old_slugs = posts
        .iter()
        .filter(|p| meta_of(p.id).iter().any(|m| m.meta_key == "_wp_old_slug"))
        .count();
    if old_slugs > 0 {
        report.notes.push(format!(
            "{old_slugs} entries have old slugs that WordPress redirects; those redirects aren't imported yet"
        ));
    }

    Ok(report)
}

struct Source {
    wp: AnyConnection,
    prefix: String,
}

impl Source {
    fn table(&self, name: &str) -> String {
        format!("{}{name}", self.prefix)
    }

    async fn options(&self) -> laravel::Result<HashMap<String, String>> {
        let sql = format!(
            "SELECT option_name, CAST(option_value AS CHAR) AS option_value FROM {} WHERE option_name NOT LIKE '\\_%transient\\_%'",
            self.table("options")
        );
        let rows = self
            .wp
            .query(AssertSqlSafe(sql))
            .select_as::<(String, String)>()
            .await?;
        Ok(rows.into_iter().collect())
    }

    async fn posts(&self) -> laravel::Result<Vec<WpPost>> {
        let sql = format!(
            "SELECT CAST(ID AS SIGNED) AS id, post_type, post_status, post_name, post_title, post_content,
                    post_excerpt, CAST(post_author AS SIGNED) AS post_author, CAST(post_parent AS SIGNED) AS post_parent,
                    CAST(menu_order AS SIGNED) AS menu_order, post_mime_type,
                    CAST(post_date_gmt AS CHAR) AS post_date_gmt, CAST(post_modified_gmt AS CHAR) AS post_modified_gmt
             FROM {} WHERE post_status <> 'auto-draft' ORDER BY ID",
            self.table("posts")
        );
        self.wp.query(AssertSqlSafe(sql)).select_as().await
    }

    async fn post_meta(&self) -> laravel::Result<HashMap<i64, Vec<WpMeta>>> {
        let sql = format!(
            "SELECT CAST(post_id AS SIGNED) AS object_id, meta_key, CAST(COALESCE(meta_value, '') AS CHAR) AS meta_value
             FROM {} WHERE meta_key IS NOT NULL ORDER BY meta_id",
            self.table("postmeta")
        );
        let mut by_post: HashMap<i64, Vec<WpMeta>> = HashMap::new();
        for row in self.wp.query(AssertSqlSafe(sql)).select_as::<WpMeta>().await? {
            by_post.entry(row.object_id).or_default().push(row);
        }
        Ok(by_post)
    }

    async fn has_table(&self, name: &str) -> laravel::Result<bool> {
        let sql = format!("SHOW TABLES LIKE '{}'", self.table(name));
        Ok(!self.wp.query(AssertSqlSafe(sql)).select().await?.is_empty())
    }
}

async fn import_settings(options: &HashMap<String, String>, report: &mut Report) -> laravel::Result<()> {
    let rows: Vec<_> = SETTINGS
        .iter()
        .filter_map(|key| {
            options
                .get(*key)
                .map(|value| values! { key: *key, value: Value::from(value.as_str()) })
        })
        .collect();
    report.imported.insert("settings", rows.len());
    if !rows.is_empty() {
        db::table("settings").upsert(rows, ["key"], ["value"]).await?;
    }
    Ok(())
}

async fn import_users(source: &Source, report: &mut Report) -> laravel::Result<()> {
    let sql = format!(
        "SELECT CAST(u.ID AS SIGNED), u.user_login, u.display_name, u.user_email, u.user_pass,
                CAST(u.user_registered AS CHAR), CAST(COALESCE(m.meta_value, '') AS CHAR)
         FROM {users} u LEFT JOIN {usermeta} m ON m.user_id = u.ID AND m.meta_key = '{prefix}capabilities'",
        users = source.table("users"),
        usermeta = source.table("usermeta"),
        prefix = source.prefix,
    );
    let users = source
        .wp
        .query(AssertSqlSafe(sql))
        .select_as::<(i64, String, String, String, String, String, String)>()
        .await?;
    report.imported.insert("users", users.len());
    for chunk in users.chunks(200) {
        let rows: Vec<_> = chunk
            .iter()
            .map(|(id, login, name, email, pass, registered, caps)| {
                let role = role(caps);
                let registered = datetime(registered);
                values! {
                    id: *id, login: login.as_str(), name: name.as_str(), email: email.as_str(),
                    password: pass.as_str(), role: role, created_at: registered, updated_at: registered,
                }
            })
            .collect();
        db::table("users")
            .upsert(
                rows,
                ["id"],
                ["login", "name", "email", "password", "role", "created_at", "updated_at"],
            )
            .await?;
    }
    Ok(())
}

/// The first role WordPress's serialized capabilities grant, such as `editor`.
fn role(capabilities: &str) -> String {
    match unserialize(capabilities) {
        Some(Php::Array(items)) => items
            .into_iter()
            .find(|(_, granted)| *granted == Php::Bool(true))
            .map(|(role, _)| role)
            .unwrap_or_else(|| "subscriber".into()),
        _ => "subscriber".into(),
    }
}

async fn import_entries<'a>(
    entries: &[&WpPost],
    meta_of: &impl Fn(i64) -> &'a Vec<WpMeta>,
    options: &HashMap<String, String>,
    report: &mut Report,
) -> laravel::Result<()> {
    let paths = paths(entries, options, report);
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

        let published = datetime(&post.post_date_gmt);
        let modified = datetime(&post.post_modified_gmt);
        rows.push(values! {
            id: post.id,
            "type": post.post_type.as_str(),
            status: post.post_status.as_str(),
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
/// parents' slugs then its own, and a post's slug when permalinks are `/%postname%/`.
fn paths(entries: &[&WpPost], options: &HashMap<String, String>, report: &mut Report) -> HashMap<i64, String> {
    let public = |p: &WpPost| matches!(p.post_status.as_str(), "publish" | "private" | "future");
    let pages: HashMap<i64, &WpPost> = entries
        .iter()
        .filter(|p| p.post_type == "page")
        .map(|p| (p.id, *p))
        .collect();
    let structure = options.get("permalink_structure").map(String::as_str).unwrap_or("");
    let posts_by_slug = structure == "/%postname%/";
    if !posts_by_slug && entries.iter().any(|p| p.post_type == "post") {
        report.notes.push(format!(
            "The permalink structure `{structure}` isn't supported yet, so posts have no path"
        ));
    }

    let mut paths = HashMap::new();
    for post in entries.iter().filter(|p| public(p) && !p.post_name.is_empty()) {
        match post.post_type.as_str() {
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
            "post" if posts_by_slug => {
                paths.insert(post.id, post.post_name.clone());
            }
            _ => {}
        }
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

async fn import_media<'a>(
    attachments: &[&WpPost],
    meta_of: &impl Fn(i64) -> &'a Vec<WpMeta>,
    report: &mut Report,
) -> laravel::Result<()> {
    let mut rows = Vec::new();
    for post in attachments {
        let meta = |key: &str| {
            meta_of(post.id)
                .iter()
                .find(|m| m.meta_key == key)
                .map(|m| m.meta_value.as_str())
        };
        let sizes = meta("_wp_attachment_metadata").and_then(unserialize);
        let dimension = |key: &str| sizes.as_ref().and_then(|s| s.get(key)).and_then(Php::as_int);
        rows.push(values! {
            id: post.id,
            slug: post.post_name.as_str(),
            title: post.post_title.as_str(),
            file: meta("_wp_attached_file").unwrap_or_default(),
            mime_type: post.post_mime_type.as_str(),
            alt: meta("_wp_attachment_image_alt").unwrap_or_default(),
            caption: post.post_excerpt.as_str(),
            description: post.post_content.as_str(),
            width: dimension("width"),
            height: dimension("height"),
            author_id: nonzero(post.post_author),
            entry_id: nonzero(post.post_parent),
            created_at: datetime(&post.post_date_gmt),
            updated_at: datetime(&post.post_modified_gmt),
        });
    }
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

async fn import_terms(source: &Source, entry_ids: &BTreeSet<i64>, report: &mut Report) -> laravel::Result<()> {
    let sql = format!(
        "SELECT CAST(tt.term_taxonomy_id AS SIGNED), CAST(tt.term_id AS SIGNED), tt.taxonomy, t.name, t.slug,
                CAST(tt.description AS CHAR), CAST(tt.parent AS SIGNED)
         FROM {tt} tt JOIN {terms} t ON t.term_id = tt.term_id",
        tt = source.table("term_taxonomy"),
        terms = source.table("terms"),
    );
    let terms = source
        .wp
        .query(AssertSqlSafe(sql))
        .select_as::<(i64, i64, String, String, String, String, i64)>()
        .await?;
    // A term's parent is a term_id; the CMS keys terms by term_taxonomy_id.
    let by_term: HashMap<(i64, &str), i64> = terms.iter().map(|t| ((t.1, t.2.as_str()), t.0)).collect();

    let mut imported = BTreeSet::new();
    let mut rows = Vec::new();
    for (id, _, taxonomy, name, slug, description, parent) in &terms {
        if taxonomy == "nav_menu" || INTERNAL_TAXONOMIES.contains(&taxonomy.as_str()) {
            continue;
        }
        if !KNOWN_TAXONOMIES.contains(&taxonomy.as_str()) {
            *report.unknown_taxonomies.entry(taxonomy.clone()).or_default() += 1;
        }
        imported.insert(*id);
        rows.push(values! {
            id: *id, taxonomy: taxonomy.as_str(), name: name.as_str(), slug: slug.as_str(),
            description: description.as_str(), parent_id: by_term.get(&(*parent, taxonomy.as_str())).copied(),
        });
    }
    report.imported.insert("terms", rows.len());
    for chunk in chunked(rows) {
        db::table("terms")
            .upsert(chunk, ["id"], ["taxonomy", "name", "slug", "description", "parent_id"])
            .await?;
    }

    let sql = format!(
        "SELECT CAST(object_id AS SIGNED), CAST(term_taxonomy_id AS SIGNED), CAST(term_order AS SIGNED) FROM {}",
        source.table("term_relationships")
    );
    let links: Vec<_> = source
        .wp
        .query(AssertSqlSafe(sql))
        .select_as::<(i64, i64, i64)>()
        .await?
        .into_iter()
        .filter(|(entry, term, _)| entry_ids.contains(entry) && imported.contains(term))
        .map(|(entry, term, position)| values! { entry_id: entry, term_id: term, position: position })
        .collect();
    report.imported.insert("entry_terms", links.len());
    for chunk in chunked(links) {
        db::table("entry_terms")
            .upsert(chunk, ["entry_id", "term_id"], ["position"])
            .await?;
    }
    Ok(())
}

async fn import_menus<'a>(
    source: &Source,
    items: &[&WpPost],
    meta_of: &impl Fn(i64) -> &'a Vec<WpMeta>,
    options: &HashMap<String, String>,
    report: &mut Report,
) -> laravel::Result<()> {
    let sql = format!(
        "SELECT CAST(tt.term_taxonomy_id AS SIGNED), t.name, t.slug, CAST(tt.term_id AS SIGNED)
         FROM {tt} tt JOIN {terms} t ON t.term_id = tt.term_id WHERE tt.taxonomy = 'nav_menu'",
        tt = source.table("term_taxonomy"),
        terms = source.table("terms"),
    );
    let menus = source
        .wp
        .query(AssertSqlSafe(sql))
        .select_as::<(i64, String, String, i64)>()
        .await?;

    // Classic themes keep menu locations in theme_mods_<theme>, keyed by term_id.
    let theme = options.get("stylesheet").cloned().unwrap_or_default();
    let locations = options
        .get(&format!("theme_mods_{theme}"))
        .and_then(|mods| unserialize(mods))
        .and_then(|mods| mods.get("nav_menu_locations").cloned());
    let location_of = |term_id: i64| match &locations {
        Some(Php::Array(items)) => items
            .iter()
            .find(|(_, id)| id.as_int() == Some(term_id))
            .map(|(name, _)| name.clone()),
        _ => None,
    };

    let rows: Vec<_> = menus
        .iter()
        .map(|(id, name, slug, term_id)| values! { id: *id, name: name.as_str(), slug: slug.as_str(), location: location_of(*term_id) })
        .collect();
    report.imported.insert("menus", rows.len());
    for chunk in chunked(rows) {
        db::table("menus")
            .upsert(chunk, ["id"], ["name", "slug", "location"])
            .await?;
    }

    let menu_ids: BTreeSet<i64> = menus.iter().map(|m| m.0).collect();
    let sql = format!(
        "SELECT CAST(object_id AS SIGNED), CAST(term_taxonomy_id AS SIGNED) FROM {}",
        source.table("term_relationships")
    );
    let menu_of: HashMap<i64, i64> = source
        .wp
        .query(AssertSqlSafe(sql))
        .select_as::<(i64, i64)>()
        .await?
        .into_iter()
        .filter(|(_, menu)| menu_ids.contains(menu))
        .collect();

    let mut rows = Vec::new();
    for item in items.iter().filter(|i| i.post_status == "publish") {
        let Some(menu_id) = menu_of.get(&item.id) else { continue };
        let meta = |key: &str| {
            meta_of(item.id)
                .iter()
                .find(|m| m.meta_key == key)
                .map(|m| m.meta_value.clone())
                .unwrap_or_default()
        };
        let kind = match meta("_menu_item_type").as_str() {
            "post_type" => "entry",
            "taxonomy" => "term",
            _ => "custom",
        };
        let target = meta("_menu_item_object_id")
            .parse::<i64>()
            .ok()
            .filter(|_| kind != "custom");
        let url = Some(meta("_menu_item_url")).filter(|u| !u.is_empty());
        rows.push(values! {
            id: item.id, menu_id: *menu_id,
            parent_id: meta("_menu_item_menu_item_parent").parse::<i64>().ok().and_then(nonzero),
            position: item.menu_order, title: item.post_title.as_str(), kind: kind, target_id: target, url: url,
        });
    }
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

async fn import_comments(source: &Source, entry_ids: &BTreeSet<i64>, report: &mut Report) -> laravel::Result<()> {
    let sql = format!(
        "SELECT CAST(comment_ID AS SIGNED), CAST(comment_post_ID AS SIGNED), CAST(comment_parent AS SIGNED),
                CAST(user_id AS SIGNED), comment_author, comment_author_email, comment_author_url,
                CAST(comment_content AS CHAR), comment_approved, comment_type, CAST(comment_date_gmt AS CHAR)
         FROM {}",
        source.table("comments")
    );
    let comments = source
        .wp
        .query(AssertSqlSafe(sql))
        .select_as::<(
            i64,
            i64,
            i64,
            i64,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
        )>()
        .await?;
    let rows: Vec<_> = comments
        .iter()
        .filter(|c| entry_ids.contains(&c.1))
        .map(
            |(id, entry, parent, user, name, email, url, content, approved, kind, date)| {
                let status = match approved.as_str() {
                    "1" => "approved",
                    "0" => "pending",
                    other => other,
                };
                let kind = if kind.is_empty() { "comment" } else { kind.as_str() };
                values! {
                    id: *id, entry_id: *entry, parent_id: nonzero(*parent), user_id: nonzero(*user),
                    author_name: name.as_str(), author_email: email.as_str(), author_url: url.as_str(),
                    content: content.as_str(), status: status, "type": kind, created_at: datetime(date),
                }
            },
        )
        .collect();
    report.imported.insert("comments", rows.len());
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
async fn import_redirects(source: &Source, report: &mut Report) -> laravel::Result<Option<BTreeSet<i64>>> {
    if !source.has_table("redirection_items").await? {
        return Ok(None);
    }
    let sql = format!(
        "SELECT CAST(id AS SIGNED), CAST(url AS CHAR), CAST(COALESCE(action_data, '') AS CHAR), CAST(action_code AS SIGNED),
                action_type, match_type, CAST(regex AS SIGNED), status
         FROM {}",
        source.table("redirection_items")
    );
    let items = source
        .wp
        .query(AssertSqlSafe(sql))
        .select_as::<(i64, String, String, i64, String, String, i64, String)>()
        .await?;
    let mut rows = Vec::new();
    let mut skipped = 0;
    for (id, url, target, code, action, matching, regex, status) in &items {
        if action != "url" || matching != "url" {
            skipped += 1;
            continue;
        }
        rows.push(values! {
            id: *id, source: url.as_str(), target: target.as_str(), status_code: *code,
            regex: *regex == 1, enabled: status == "enabled",
        });
    }
    if skipped > 0 {
        report.notes.push(format!(
            "{skipped} Redirection rules use conditions the CMS can't map yet and weren't imported"
        ));
    }
    report.imported.insert("redirects", rows.len());
    let ids = items
        .iter()
        .filter(|(_, _, _, _, action, matching, ..)| action == "url" && matching == "url")
        .map(|item| item.0)
        .collect();
    for chunk in chunked(rows) {
        db::table("redirects")
            .upsert(chunk, ["id"], ["source", "target", "status_code", "regex", "enabled"])
            .await?;
    }
    Ok(Some(ids))
}

fn report_plugins(options: &HashMap<String, String>, report: &mut Report) {
    let Some(Php::Array(active)) = options.get("active_plugins").and_then(|v| unserialize(v)) else {
        return;
    };
    for (_, file) in active {
        let Some(file) = file.as_str() else { continue };
        let slug = file
            .split('/')
            .next()
            .unwrap_or(file)
            .trim_end_matches(".php")
            .to_owned();
        let status = PORTED_PLUGINS
            .iter()
            .find(|(p, _)| *p == slug)
            .map(|(_, s)| *s)
            .unwrap_or("not ported");
        report.plugins.push(PluginStatus { plugin: slug, status });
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
    for id in &stale {
        db::table(table).filter(db::col("id").eq(*id)).delete().await?;
    }
    if !stale.is_empty() {
        report.removed.insert(table, stale.len());
    }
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
    fn reads_the_granted_role_not_the_first_one() {
        assert_eq!(role(r#"a:2:{s:13:"administrator";b:0;s:6:"editor";b:1;}"#), "editor");
        assert_eq!(role(""), "subscriber");
    }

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
