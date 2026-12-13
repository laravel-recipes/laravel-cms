//! Reads a WordPress site over its REST API with an administrator's Application
//! Password, so it works on any host. The API hides password hashes, term
//! taxonomy IDs, meta not registered for REST, and some options. The companion
//! plugin in `wordpress-plugin/` exports those; without it the snapshot says
//! what it couldn't see.

use std::collections::HashMap;

use laravel::http::client::{self, PendingRequest};
use serde_json::Value;

use super::snapshot::{self, Comment, Media, Menu, MenuItem, Redirect, Snapshot, Term, User, WpMeta, WpPost};

/// Where the companion plugin answers.
const EXPORT_NAMESPACE: &str = "laravel-cms/v1";

pub async fn read(url: &str, username: &str, password: &str) -> laravel::Result<Snapshot> {
    let mut site = Site {
        api: client::base_url(url.trim_end_matches('/'))
            .basic_auth(username, password)
            .accept_json(),
        rest_route: false,
    };
    // `/wp-json/` only routes when the site has pretty permalinks. Under plain
    // permalinks WordPress answers it with the front page, and serves the API on
    // `?rest_route=` instead.
    let index = match site.json("/").await {
        Ok(index) if index.get("namespaces").is_some() => index,
        _ => {
            site.rest_route = true;
            site.json("/").await.map_err(|_| {
                laravel::Error::msg(format!(
                    "{url} doesn't answer on WordPress's REST API, at /wp-json/ or ?rest_route=/"
                ))
            })?
        }
    };
    let namespaces: Vec<&str> = index["namespaces"]
        .as_array()
        .map(|list| list.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if index["authentication"]["application-passwords"].is_null() {
        return Err(laravel::Error::msg(
            "This site has Application Passwords turned off. Security plugins such as Wordfence turn them off by default; an administrator can turn them back on.",
        ));
    }
    let export = if namespaces.contains(&EXPORT_NAMESPACE) {
        Some(site.export().await?)
    } else {
        None
    };

    let mut snapshot = Snapshot {
        source: text(&index["url"]),
        ..Snapshot::default()
    };
    if export.is_none() {
        snapshot.notes.push(
            "The Laravel CMS Export plugin isn't active, so users have no password hashes, term IDs are WordPress's term IDs, and only meta registered for the REST API was imported".to_owned(),
        );
    }
    let term_ids = export.as_ref().map(|e| &e.term_ids);
    let tt = |term_id: i64, taxonomy: &str| {
        term_ids
            .and_then(|ids| ids.get(&(term_id, taxonomy.to_owned())).copied())
            .unwrap_or(term_id)
    };

    snapshot.options = site.options(&index).await?;
    snapshot.users = site.users().await?;

    let taxonomies = site.json("/wp/v2/taxonomies?context=edit").await?;
    let rest_base_of = |taxonomy: &str| text(&taxonomies[taxonomy]["rest_base"]);
    let types = site.json("/wp/v2/types?context=edit").await?;
    for (name, kind) in types.as_object().into_iter().flatten() {
        // Block-editor menus are WordPress's own type, but navigation blocks show them.
        if matches!(name.as_str(), "attachment" | "nav_menu_item") || name.starts_with("wp_") && name != "wp_navigation"
        {
            continue;
        }
        let base = format!("/{}/{}", text(&kind["rest_namespace"]), text(&kind["rest_base"]));
        let posts = site
            .all(&format!(
                "{base}?context=edit&status=publish,future,draft,pending,private,trash"
            ))
            .await?;
        for post in posts {
            let id = int(&post["id"]);
            for taxonomy in kind["taxonomies"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                for term in post[rest_base_of(taxonomy)].as_array().into_iter().flatten() {
                    snapshot.entry_terms.push((id, tt(int(term), taxonomy), 0));
                }
            }
            for revision in site
                .optional(&format!("{base}/{id}/revisions?context=edit&per_page=100"))
                .await?
            {
                snapshot.posts.push(wp_post(&revision, "revision", "inherit", id));
            }
            snapshot.meta.insert(id, rest_meta(id, &post));
            snapshot
                .posts
                .push(wp_post(&post, name, &text(&post["status"]), int(&post["parent"])));
        }
    }

    for item in site.all("/wp/v2/media?context=edit").await? {
        snapshot.media.push(media(&item));
    }

    for (taxonomy, details) in taxonomies.as_object().into_iter().flatten() {
        if matches!(taxonomy.as_str(), "nav_menu" | "wp_pattern_category") {
            continue;
        }
        let path = format!(
            "/{}/{}?context=edit",
            text(&details["rest_namespace"]),
            text(&details["rest_base"])
        );
        for term in site.all(&path).await? {
            let term_id = int(&term["id"]);
            snapshot.terms.push(Term {
                id: tt(term_id, taxonomy),
                term_id,
                taxonomy: taxonomy.clone(),
                name: text(&term["name"]),
                slug: text(&term["slug"]),
                description: text(&term["description"]),
                parent: int(&term["parent"]),
            });
        }
    }

    for menu in site.all("/wp/v2/menus?context=edit").await? {
        snapshot.menus.push(Menu {
            id: tt(int(&menu["id"]), "nav_menu"),
            name: text(&menu["name"]),
            slug: text(&menu["slug"]),
            location: menu["locations"][0].as_str().map(str::to_owned),
        });
    }
    for item in site.all("/wp/v2/menu-items?context=edit").await? {
        if text(&item["status"]) != "publish" {
            continue;
        }
        let kind = snapshot::menu_item_kind(&text(&item["type"]));
        snapshot.menu_items.push(MenuItem {
            id: int(&item["id"]),
            menu_id: tt(int(&item["menus"]), "nav_menu"),
            parent_id: int(&item["parent"]),
            position: int(&item["menu_order"]),
            title: raw(&item["title"]),
            kind,
            target_id: (kind != "custom").then_some(int(&item["object_id"])),
            url: Some(text(&item["url"])).filter(|u| kind == "custom" && !u.is_empty()),
        });
    }

    for status in ["all", "spam", "trash"] {
        for comment in site
            .all(&format!("/wp/v2/comments?context=edit&status={status}"))
            .await?
        {
            snapshot.comments.push(self::comment(&comment));
        }
    }

    if namespaces.contains(&"redirection/v1") {
        snapshot.redirects = Some(site.redirects().await?);
    }

    match site.optional("/wp/v2/plugins").await {
        Ok(plugins) => {
            snapshot.active_plugins = plugins
                .iter()
                .filter(|p| p["status"] == "active")
                .map(|p| text(&p["plugin"]).split('/').next().unwrap_or_default().to_owned())
                .collect();
        }
        Err(_) => snapshot.notes.push("Couldn't list the site's plugins".to_owned()),
    }

    if let Some(export) = export {
        for user in &mut snapshot.users {
            user.password = export.passwords.get(&user.id).cloned();
        }
        snapshot.options.extend(export.options);
        snapshot.meta = export.meta;
        for (kind, count) in export.hidden_types {
            snapshot.notes.push(format!(
                "{count} `{kind}` posts weren't imported, because WordPress doesn't show that type in its REST API"
            ));
        }
    }
    Ok(snapshot)
}

/// What the companion plugin exports that the REST API hides.
struct Export {
    passwords: HashMap<i64, String>,
    options: HashMap<String, String>,
    /// `term_taxonomy_id` by term ID and taxonomy.
    term_ids: HashMap<(i64, String), i64>,
    meta: HashMap<i64, Vec<WpMeta>>,
    /// Post types the REST API doesn't show, with how many posts each has.
    hidden_types: Vec<(String, i64)>,
}

struct Site {
    api: PendingRequest,
    /// Whether the API answers on `?rest_route=` rather than `/wp-json/`.
    rest_route: bool,
}

impl Site {
    /// Where an API path, such as `/wp/v2/posts?context=edit`, answers on this site.
    fn route(&self, path: &str) -> String {
        if !self.rest_route {
            return format!("/wp-json{path}");
        }
        match path.split_once('?') {
            Some((route, query)) => format!("/?rest_route={route}&{query}"),
            None => format!("/?rest_route={path}"),
        }
    }

    async fn json(&self, path: &str) -> laravel::Result<Value> {
        let response = self.api.get(self.route(path)).await?;
        if !response.successful() {
            return Err(laravel::Error::msg(format!(
                "WordPress answered {} for {path}",
                response.status()
            )));
        }
        Ok(response.json()?)
    }

    /// Every page of a collection.
    async fn all(&self, path: &str) -> laravel::Result<Vec<Value>> {
        let separator = if path.contains('?') { '&' } else { '?' };
        let mut items = Vec::new();
        for page in 1.. {
            let path = format!("{path}{separator}per_page=100&page={page}");
            let response = self.api.get(self.route(&path)).await?;
            if !response.successful() {
                return Err(laravel::Error::msg(format!(
                    "WordPress answered {} for {path}",
                    response.status()
                )));
            }
            let pages: usize = response
                .header("x-wp-totalpages")
                .and_then(|p| p.parse().ok())
                .unwrap_or(1);
            items.extend(response.json::<Vec<Value>>()?);
            if page >= pages {
                break;
            }
        }
        Ok(items)
    }

    /// A list that some sites don't offer, such as a type without revisions.
    async fn optional(&self, path: &str) -> laravel::Result<Vec<Value>> {
        let response = self.api.get(self.route(path)).await?;
        if response.status() == 401 || response.status() == 403 || response.status() == 404 {
            return Ok(Vec::new());
        }
        Ok(response.json::<Vec<Value>>().unwrap_or_default())
    }

    /// The options the importer keeps, from the site index and settings. The
    /// permalink structure isn't among them, so it's read off a post's.
    async fn options(&self, index: &Value) -> laravel::Result<HashMap<String, String>> {
        let settings = self.json("/wp/v2/settings").await?;
        let mut options = HashMap::new();
        for (option, value) in [
            ("blogname", &settings["title"]),
            ("blogdescription", &settings["description"]),
            ("siteurl", &index["url"]),
            ("home", &index["home"]),
            ("admin_email", &settings["email"]),
            ("show_on_front", &settings["show_on_front"]),
            ("page_on_front", &settings["page_on_front"]),
            ("page_for_posts", &settings["page_for_posts"]),
            ("date_format", &settings["date_format"]),
            ("time_format", &settings["time_format"]),
            ("timezone_string", &settings["timezone"]),
            ("start_of_week", &settings["start_of_week"]),
            ("posts_per_page", &settings["posts_per_page"]),
            ("default_category", &settings["default_category"]),
            ("site_icon", &settings["site_icon"]),
        ] {
            if !value.is_null() {
                options.insert(option.to_owned(), text(value));
            }
        }
        let home = text(&index["home"]);
        let sample = self.json("/wp/v2/posts?context=edit&per_page=1").await?;
        let sample = match sample[0]["permalink_template"].as_str() {
            Some(template) => Some(template.to_owned()),
            None => self.json("/wp/v2/pages?context=edit&per_page=1").await?[0]["permalink_template"]
                .as_str()
                .map(str::to_owned),
        };
        if let Some(template) = sample {
            options.insert("permalink_structure".to_owned(), permalink_structure(&template, &home));
        }
        Ok(options)
    }

    async fn users(&self) -> laravel::Result<Vec<User>> {
        Ok(self
            .all("/wp/v2/users?context=edit")
            .await?
            .iter()
            .map(|user| User {
                id: int(&user["id"]),
                login: text(&user["username"]),
                name: text(&user["name"]),
                email: text(&user["email"]),
                nicename: text(&user["slug"]),
                password: None,
                registered: gmt(&Value::from(
                    text(&user["registered_date"]).chars().take(19).collect::<String>(),
                )),
                role: user["roles"][0].as_str().unwrap_or("subscriber").to_owned(),
            })
            .collect())
    }

    async fn redirects(&self) -> laravel::Result<Vec<Redirect>> {
        let mut redirects = Vec::new();
        for page in 0.. {
            let body = self
                .json(&format!("/redirection/v1/redirect?per_page=200&page={page}"))
                .await?;
            let items = body["items"].as_array().cloned().unwrap_or_default();
            for item in &items {
                redirects.push(Redirect {
                    id: int(&item["id"]),
                    source: text(&item["url"]),
                    target: text(&item["action_data"]["url"]),
                    status_code: int(&item["action_code"]),
                    action_type: text(&item["action_type"]),
                    match_type: text(&item["match_type"]),
                    regex: item["regex"] == true,
                    enabled: item["enabled"] == true,
                });
            }
            if items.is_empty() || redirects.len() >= usize::try_from(int(&body["total"])).unwrap_or(0) {
                break;
            }
        }
        Ok(redirects)
    }

    async fn export(&self) -> laravel::Result<Export> {
        let site = self.json(&format!("/{EXPORT_NAMESPACE}/site")).await?;
        let mut export = Export {
            passwords: site["users"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|u| (int(&u["id"]), text(&u["password"])))
                .collect(),
            options: site["options"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(name, value)| (name.clone(), text(value)))
                .collect(),
            term_ids: site["terms"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|t| ((int(&t["term_id"]), text(&t["taxonomy"])), int(&t["term_taxonomy_id"])))
                .collect(),
            meta: HashMap::new(),
            hidden_types: site["hidden_types"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(name, count)| (name.clone(), int(count)))
                .collect(),
        };
        let mut after = 0;
        loop {
            let page = self.json(&format!("/{EXPORT_NAMESPACE}/meta?after={after}")).await?;
            for row in page["meta"].as_array().into_iter().flatten() {
                let object_id = int(&row[0]);
                export.meta.entry(object_id).or_default().push(WpMeta {
                    object_id,
                    meta_key: text(&row[1]),
                    meta_value: text(&row[2]),
                });
            }
            match page["next"].as_i64() {
                Some(next) => after = next,
                None => break,
            }
        }
        Ok(export)
    }
}

fn wp_post(post: &Value, kind: &str, status: &str, parent: i64) -> WpPost {
    WpPost {
        id: int(&post["id"]),
        post_type: kind.to_owned(),
        post_status: status.to_owned(),
        post_name: text(&post["slug"]),
        post_title: raw(&post["title"]),
        post_content: raw(&post["content"]),
        post_excerpt: raw(&post["excerpt"]),
        // Only `context=edit` shows it, and revisions have none.
        post_password: text(&post["password"]),
        post_author: int(&post["author"]),
        post_parent: parent,
        menu_order: int(&post["menu_order"]),
        post_mime_type: String::new(),
        post_date_gmt: gmt(&post["date_gmt"]),
        post_date: text(&post["date"]),
        permalink_template: post["permalink_template"].as_str().map(str::to_owned),
        post_modified_gmt: gmt(&post["modified_gmt"]),
        // Types without comments, such as revisions, have none.
        comment_status: text(&post["comment_status"]),
    }
}

/// An entry's meta as the REST API shows it: its registered meta, ACF fields in
/// groups shown in REST, and the featured image and template, which the API
/// gives fields of their own.
fn rest_meta(id: i64, post: &Value) -> Vec<WpMeta> {
    let mut meta = Vec::new();
    let mut add = |key: &str, value: &Value| {
        let values = match value {
            Value::Array(values) => values.clone(),
            value => vec![value.clone()],
        };
        for value in values {
            // Registered meta the post never set comes back as its empty default.
            if matches!(&value, Value::Null | Value::Bool(false)) || value == "" {
                continue;
            }
            meta.push(WpMeta {
                object_id: id,
                meta_key: key.to_owned(),
                meta_value: text(&value),
            });
        }
    };
    for source in [&post["meta"], &post["acf"]] {
        for (key, value) in source.as_object().into_iter().flatten() {
            add(key, value);
        }
    }
    if int(&post["featured_media"]) > 0 {
        add("_thumbnail_id", &post["featured_media"]);
    }
    add("_wp_page_template", &post["template"]);
    meta
}

fn media(item: &Value) -> Media {
    let details = &item["media_details"];
    let file = details["file"].as_str().map(str::to_owned).unwrap_or_else(|| {
        text(&item["source_url"])
            .split_once("/uploads/")
            .map(|(_, file)| file.to_owned())
            .unwrap_or_default()
    });
    Media {
        id: int(&item["id"]),
        slug: text(&item["slug"]),
        title: raw(&item["title"]),
        file,
        mime_type: text(&item["mime_type"]),
        alt: text(&item["alt_text"]),
        caption: raw(&item["caption"]),
        description: raw(&item["description"]),
        width: details["width"].as_i64(),
        height: details["height"].as_i64(),
        sizes: details["sizes"]
            .as_object()
            .into_iter()
            .flatten()
            // REST adds `full`, which is the original itself.
            .filter(|(name, _)| *name != "full")
            .filter_map(|(name, size)| {
                let value = serde_json::json!({
                    "file": size["file"].as_str()?,
                    "width": size["width"].as_i64(),
                    "height": size["height"].as_i64(),
                    "mime_type": size["mime_type"].as_str(),
                });
                Some((name.clone(), value))
            })
            .collect(),
        author_id: int(&item["author"]),
        parent_id: int(&item["post"]),
        date_gmt: gmt(&item["date_gmt"]),
        modified_gmt: gmt(&item["modified_gmt"]),
    }
}

fn comment(comment: &Value) -> Comment {
    let status = match text(&comment["status"]).as_str() {
        "hold" => "pending".to_owned(),
        status => status.to_owned(),
    };
    Comment {
        id: int(&comment["id"]),
        entry_id: int(&comment["post"]),
        parent_id: int(&comment["parent"]),
        user_id: int(&comment["author"]),
        author_name: text(&comment["author_name"]),
        author_email: text(&comment["author_email"]),
        author_url: text(&comment["author_url"]),
        content: raw(&comment["content"]),
        status,
        kind: Some(text(&comment["type"]))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "comment".to_owned()),
        date_gmt: gmt(&comment["date_gmt"]),
    }
}

/// The permalink structure behind a post's or page's permalink template, such
/// as `http://example.com/%postname%/`. WordPress fills in dates and IDs before
/// the API shows it, so only `/%postname%/` structures come back exactly; any
/// other keeps its trailing slash, which is what the CMS needs from it.
fn permalink_structure(template: &str, home: &str) -> String {
    let path = template.strip_prefix(home.trim_end_matches('/')).unwrap_or(template);
    if path.contains('?') {
        return String::new();
    }
    match path {
        "/%postname%/" | "/%pagename%/" => "/%postname%/".to_owned(),
        "/%postname%" | "/%pagename%" => "/%postname%".to_owned(),
        other => other.to_owned(),
    }
}

/// A string, or a number or boolean written as WordPress stores it.
fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        Value::Bool(b) => if *b { "1" } else { "" }.to_owned(),
        other => other.to_string(),
    }
}

/// The unrendered text of a field the API shows as `{ raw, rendered }`.
fn raw(value: &Value) -> String {
    match value.get("raw") {
        Some(raw) => text(raw),
        None => text(value),
    }
}

fn int(value: &Value) -> i64 {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
        .unwrap_or(0)
}

/// The API's `2026-12-10T11:36:17` as WordPress stores it, or empty.
fn gmt(value: &Value) -> String {
    value.as_str().map(|d| d.replace('T', " ")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_permalink_structure_off_a_template() {
        let home = "https://acme.test";
        assert_eq!(
            permalink_structure("https://acme.test/%postname%/", home),
            "/%postname%/"
        );
        assert_eq!(permalink_structure("https://acme.test/%pagename%", home), "/%postname%");
        // Dated structures come back with the date filled in, but keep their slash.
        assert_eq!(
            permalink_structure("https://acme.test/2030/%postname%/", home),
            "/2030/%postname%/"
        );
        assert_eq!(permalink_structure("https://acme.test/?p=14", home), "");
    }
}
