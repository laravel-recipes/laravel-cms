//! Reads a WordPress site straight from its database, through the `wordpress`
//! connection. It sees everything, password hashes and plugin tables included.

use std::collections::{BTreeSet, HashMap};

use laravel::db::sqlx::AssertSqlSafe;
use laravel::db::{self, AnyConnection};

use super::snapshot::{self, Comment, Media, Menu, MenuItem, Redirect, Snapshot, Term, User, WpMeta, WpPost};
use super::unserialize::{Php, unserialize};

pub async fn read(prefix: &str) -> laravel::Result<Snapshot> {
    if prefix.is_empty() || !prefix.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(laravel::Error::msg(format!(
            "`{prefix}` isn't a WordPress table prefix"
        )));
    }
    let source = Source {
        wp: db::connection("wordpress")?,
        prefix: prefix.to_owned(),
    };

    let options = source.options().await?;
    let mut posts = source.posts().await?;
    let meta = source.post_meta().await?;
    let relationships = source.relationships().await?;
    let (menus, terms) = source.terms(&options).await?;

    let empty = Vec::new();
    let meta_of = |id: i64| meta.get(&id).unwrap_or(&empty);
    let media = posts
        .iter()
        .filter(|p| p.post_type == "attachment")
        .map(|p| media(p, meta_of(p.id)))
        .collect();
    let menu_ids: BTreeSet<i64> = menus.iter().map(|m| m.id).collect();
    let menu_of: HashMap<i64, i64> = relationships
        .iter()
        .filter(|(_, term, _)| menu_ids.contains(term))
        .map(|(item, menu, _)| (*item, *menu))
        .collect();
    let menu_items = posts
        .iter()
        .filter(|p| p.post_type == "nav_menu_item" && p.post_status == "publish")
        .filter_map(|p| Some(menu_item(p, *menu_of.get(&p.id)?, meta_of(p.id))))
        .collect();
    posts.retain(|p| !matches!(p.post_type.as_str(), "attachment" | "nav_menu_item"));

    Ok(Snapshot {
        source: options.get("siteurl").cloned().unwrap_or_default(),
        users: source.users().await?,
        comments: source.comments().await?,
        redirects: source.redirects().await?,
        active_plugins: active_plugins(&options),
        entry_terms: relationships,
        options,
        posts,
        meta,
        media,
        terms,
        menus,
        menu_items,
        notes: Vec::new(),
    })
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

    async fn users(&self) -> laravel::Result<Vec<User>> {
        let sql = format!(
            "SELECT CAST(u.ID AS SIGNED), u.user_login, u.display_name, u.user_email, u.user_nicename, u.user_pass,
                    CAST(u.user_registered AS CHAR), CAST(COALESCE(m.meta_value, '') AS CHAR)
             FROM {users} u LEFT JOIN {usermeta} m ON m.user_id = u.ID AND m.meta_key = '{prefix}capabilities'",
            users = self.table("users"),
            usermeta = self.table("usermeta"),
            prefix = self.prefix,
        );
        let rows = self
            .wp
            .query(AssertSqlSafe(sql))
            .select_as::<(i64, String, String, String, String, String, String, String)>()
            .await?;
        Ok(rows
            .into_iter()
            .map(|(id, login, name, email, nicename, password, registered, caps)| User {
                id,
                login,
                name,
                email,
                nicename,
                password: Some(password),
                registered,
                role: role(&caps),
            })
            .collect())
    }

    async fn posts(&self) -> laravel::Result<Vec<WpPost>> {
        let sql = format!(
            "SELECT CAST(ID AS SIGNED) AS id, post_type, post_status, post_name, post_title, post_content,
                    post_excerpt, post_password, CAST(post_author AS SIGNED) AS post_author, CAST(post_parent AS SIGNED) AS post_parent,
                    CAST(menu_order AS SIGNED) AS menu_order, post_mime_type,
                    CAST(post_date_gmt AS CHAR) AS post_date_gmt, CAST(post_date AS CHAR) AS post_date,
                    CAST(NULL AS CHAR) AS permalink_template, CAST(post_modified_gmt AS CHAR) AS post_modified_gmt,
                    comment_status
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

    async fn relationships(&self) -> laravel::Result<Vec<(i64, i64, i64)>> {
        let sql = format!(
            "SELECT CAST(object_id AS SIGNED), CAST(term_taxonomy_id AS SIGNED), CAST(term_order AS SIGNED) FROM {}",
            self.table("term_relationships")
        );
        self.wp.query(AssertSqlSafe(sql)).select_as().await
    }

    /// Menus, which WordPress keeps as `nav_menu` terms, and every other term.
    async fn terms(&self, options: &HashMap<String, String>) -> laravel::Result<(Vec<Menu>, Vec<Term>)> {
        let sql = format!(
            "SELECT CAST(tt.term_taxonomy_id AS SIGNED), CAST(tt.term_id AS SIGNED), tt.taxonomy, t.name, t.slug,
                    CAST(tt.description AS CHAR), CAST(tt.parent AS SIGNED)
             FROM {tt} tt JOIN {terms} t ON t.term_id = tt.term_id",
            tt = self.table("term_taxonomy"),
            terms = self.table("terms"),
        );
        let rows = self
            .wp
            .query(AssertSqlSafe(sql))
            .select_as::<(i64, i64, String, String, String, String, i64)>()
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

        let mut menus = Vec::new();
        let mut terms = Vec::new();
        for (id, term_id, taxonomy, name, slug, description, parent) in rows {
            if taxonomy == "nav_menu" {
                menus.push(Menu {
                    id,
                    name,
                    slug,
                    location: location_of(term_id),
                });
            } else {
                terms.push(Term {
                    id,
                    term_id,
                    taxonomy,
                    name,
                    slug,
                    description,
                    parent,
                });
            }
        }
        Ok((menus, terms))
    }

    async fn comments(&self) -> laravel::Result<Vec<Comment>> {
        let sql = format!(
            "SELECT CAST(comment_ID AS SIGNED), CAST(comment_post_ID AS SIGNED), CAST(comment_parent AS SIGNED),
                    CAST(user_id AS SIGNED), comment_author, comment_author_email, comment_author_url,
                    CAST(comment_content AS CHAR), comment_approved, comment_type, CAST(comment_date_gmt AS CHAR)
             FROM {}",
            self.table("comments")
        );
        let rows = self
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
        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    entry_id,
                    parent_id,
                    user_id,
                    author_name,
                    author_email,
                    author_url,
                    content,
                    approved,
                    kind,
                    date_gmt,
                )| {
                    let status = match approved.as_str() {
                        "1" => "approved".to_owned(),
                        "0" => "pending".to_owned(),
                        _ => approved,
                    };
                    let kind = if kind.is_empty() { "comment".to_owned() } else { kind };
                    Comment {
                        id,
                        entry_id,
                        parent_id,
                        user_id,
                        author_name,
                        author_email,
                        author_url,
                        content,
                        status,
                        kind,
                        date_gmt,
                    }
                },
            )
            .collect())
    }

    async fn redirects(&self) -> laravel::Result<Option<Vec<Redirect>>> {
        let sql = format!("SHOW TABLES LIKE '{}'", self.table("redirection_items"));
        if self.wp.query(AssertSqlSafe(sql)).select().await?.is_empty() {
            return Ok(None);
        }
        let sql = format!(
            "SELECT CAST(id AS SIGNED), CAST(url AS CHAR), CAST(COALESCE(action_data, '') AS CHAR), CAST(action_code AS SIGNED),
                    action_type, match_type, CAST(regex AS SIGNED), status
             FROM {}",
            self.table("redirection_items")
        );
        let rows = self
            .wp
            .query(AssertSqlSafe(sql))
            .select_as::<(i64, String, String, i64, String, String, i64, String)>()
            .await?;
        Ok(Some(
            rows.into_iter()
                .map(
                    |(id, source, target, status_code, action_type, match_type, regex, status)| Redirect {
                        id,
                        source,
                        target,
                        status_code,
                        action_type,
                        match_type,
                        regex: regex == 1,
                        enabled: status == "enabled",
                    },
                )
                .collect(),
        ))
    }
}

fn media(post: &WpPost, meta: &[WpMeta]) -> Media {
    let meta = |key: &str| meta.iter().find(|m| m.meta_key == key).map(|m| m.meta_value.as_str());
    let sizes = meta("_wp_attachment_metadata").and_then(unserialize);
    let dimension = |key: &str| sizes.as_ref().and_then(|s| s.get(key)).and_then(Php::as_int);
    Media {
        id: post.id,
        slug: post.post_name.clone(),
        title: post.post_title.clone(),
        file: meta("_wp_attached_file").unwrap_or_default().to_owned(),
        mime_type: post.post_mime_type.clone(),
        alt: meta("_wp_attachment_image_alt").unwrap_or_default().to_owned(),
        caption: post.post_excerpt.clone(),
        description: post.post_content.clone(),
        width: dimension("width"),
        height: dimension("height"),
        sizes: match sizes.as_ref().and_then(|s| s.get("sizes")) {
            Some(Php::Array(sizes)) => sizes
                .iter()
                .filter_map(|(name, size)| {
                    let file = size.get("file")?.as_str()?;
                    let value = serde_json::json!({
                        "file": file,
                        "width": size.get("width").and_then(Php::as_int),
                        "height": size.get("height").and_then(Php::as_int),
                        "mime_type": size.get("mime-type").and_then(Php::as_str),
                    });
                    Some((name.clone(), value))
                })
                .collect(),
            _ => Default::default(),
        },
        author_id: post.post_author,
        parent_id: post.post_parent,
        date_gmt: post.post_date_gmt.clone(),
        modified_gmt: post.post_modified_gmt.clone(),
    }
}

fn menu_item(post: &WpPost, menu_id: i64, meta: &[WpMeta]) -> MenuItem {
    let meta = |key: &str| {
        meta.iter()
            .find(|m| m.meta_key == key)
            .map(|m| m.meta_value.clone())
            .unwrap_or_default()
    };
    let kind = snapshot::menu_item_kind(&meta("_menu_item_type"));
    MenuItem {
        id: post.id,
        menu_id,
        parent_id: meta("_menu_item_menu_item_parent").parse().unwrap_or(0),
        position: post.menu_order,
        title: post.post_title.clone(),
        kind,
        target_id: meta("_menu_item_object_id").parse().ok().filter(|_| kind != "custom"),
        url: Some(meta("_menu_item_url")).filter(|u| !u.is_empty()),
    }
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

/// The slugs of the active plugins, such as `wordpress-seo`.
fn active_plugins(options: &HashMap<String, String>) -> Vec<String> {
    let Some(Php::Array(active)) = options.get("active_plugins").and_then(|v| unserialize(v)) else {
        return Vec::new();
    };
    active
        .iter()
        .filter_map(|(_, file)| file.as_str())
        .map(|file| {
            file.split('/')
                .next()
                .unwrap_or(file)
                .trim_end_matches(".php")
                .to_owned()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_granted_role_not_the_first_one() {
        assert_eq!(role(r#"a:2:{s:13:"administrator";b:0;s:6:"editor";b:1;}"#), "editor");
        assert_eq!(role(""), "subscriber");
    }
}
