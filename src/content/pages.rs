//! Public pages, rendered when content changes instead of on every request.
//!
//! `refresh` renders every public URL, stores the pages whose HTML changed and asks
//! Laravel Cloud to purge their edge-cached copies. Requests serve the stored HTML,
//! so a page leaves the edge cache only when it really changed.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use laravel::db::{self, values};
use laravel::http::client;
use laravel::prelude::*;
use laravel::process::Process;
use laravel::time::Dates;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::blocks::{self, BlockData};
use super::render::{self, Context, Image};
use super::seo;
use super::{Entry, Media, Site};
use crate::config::services::Cloud;

/// More stale paths than this purge the whole environment in one call.
const PURGE_EVERYTHING_ABOVE: usize = 50;

/// The Node script that renders pages, built by `npm run build`.
const RENDERER: &str = "bootstrap/site/render.js";

/// Where the page for URLs with nothing on them is stored. Request paths start
/// with a slash, so none can ask for it.
const NOT_FOUND: &str = "404";

pub struct Page {
    pub status: u16,
    pub html: String,
    /// Blocks and shortcodes the page couldn't render, comma-separated.
    pub unrendered: Option<String>,
}

#[derive(db::FromRow)]
struct StoredPage {
    status: i64,
    html: String,
    unrendered: Option<String>,
}

impl Page {
    pub async fn stored(path: &str) -> laravel::Result<Option<Self>> {
        let stored: Option<StoredPage> = db::query!("SELECT status, html, unrendered FROM pages WHERE path = {path}")
            .select_one_as()
            .await?;
        Ok(stored.map(|page| Self {
            status: u16::try_from(page.status).unwrap_or(200),
            html: page.html,
            unrendered: page.unrendered,
        }))
    }

    fn hash(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(self.status.to_be_bytes());
        hasher.update(self.unrendered.as_deref().unwrap_or_default());
        hasher.update(&self.html);
        hex::encode(hasher.finalize())
    }
}

/// What a refresh changed: paths whose HTML is new or different, and paths that
/// no longer have a page.
#[derive(Debug, Default)]
pub struct Refresh {
    pub rendered: usize,
    pub changed: Vec<String>,
    pub removed: Vec<String>,
}

#[derive(db::FromRow)]
struct StoredHash {
    path: String,
    hash: String,
}

/// Renders every public page, stores the ones that changed, and purges their
/// edge-cached copies.
pub async fn refresh() -> laravel::Result<Refresh> {
    let site = Site::load().await?;
    let mut drafts = BTreeMap::new();
    drafts.insert("/".to_owned(), home_draft(&site).await?);
    drafts.insert(NOT_FOUND.to_owned(), not_found_draft(&site)?);
    for entry in Entry::public().await? {
        let url = site.url(entry.id, entry.path.as_deref().unwrap_or_default());
        // The static front page answers on `/`, which `home_draft` drew.
        if url != "/" {
            drafts.insert(url, entry_draft(&site, entry).await?);
        }
    }
    let paths: Vec<String> = drafts.keys().cloned().collect();
    let pages: BTreeMap<String, Page> = paths
        .into_iter()
        .zip(draw(&site, drafts.into_values().collect()).await?)
        .collect();

    let stored: HashMap<String, String> = db::query!("SELECT path, hash FROM pages")
        .select_as::<StoredHash>()
        .await?
        .into_iter()
        .map(|row| (row.path, row.hash))
        .collect();

    let mut refresh = Refresh {
        rendered: pages.len(),
        ..Refresh::default()
    };
    let now = laravel::now();
    for (path, page) in &pages {
        let hash = page.hash();
        if stored.get(path) == Some(&hash) {
            continue;
        }
        db::table("pages")
            .upsert(
                vec![values! {
                    path: path.as_str(), status: i64::from(page.status), html: page.html.as_str(),
                    unrendered: page.unrendered.as_deref(), hash: hash.as_str(), rendered_at: now.clone(),
                }],
                ["path"],
                ["status", "html", "unrendered", "hash", "rendered_at"],
            )
            .await?;
        refresh.changed.push(path.clone());
    }
    for path in stored.keys().filter(|path| !pages.contains_key(*path)) {
        db::table("pages")
            .filter(db::col("path").eq(path.as_str()))
            .delete()
            .await?;
        refresh.removed.push(path.clone());
    }

    let cloud = laravel::config().section::<Cloud>().clone();
    if cloud.token.is_some() && cloud.environment.is_some() {
        let stale: Vec<_> = refresh
            .changed
            .iter()
            .chain(&refresh.removed)
            // The not-found page has no URL of its own to purge.
            .filter(|path| path.starts_with('/'))
            .map(|path| values! { path: path.as_str() })
            .collect();
        if !stale.is_empty() {
            db::table("page_purges").upsert(stale, ["path"], ["path"]).await?;
        }
        purge(&cloud).await?;
    }
    Ok(refresh)
}

#[derive(db::FromRow)]
struct PendingPurge {
    path: String,
}

/// Purges every pending path from Cloud's edge cache, keeping the ones that fail
/// for the next refresh.
async fn purge(cloud: &Cloud) -> laravel::Result<()> {
    let (Some(token), Some(environment)) = (&cloud.token, &cloud.environment) else {
        return Ok(());
    };
    let pending: Vec<String> = db::query!("SELECT path FROM page_purges ORDER BY path")
        .select_as::<PendingPurge>()
        .await?
        .into_iter()
        .map(|row| row.path)
        .collect();
    let url = format!(
        "{}/environments/{environment}/purge-edge-cache",
        cloud.api_url.trim_end_matches('/')
    );

    let requests: Vec<(serde_json::Value, Vec<String>)> = if pending.len() > PURGE_EVERYTHING_ABOVE {
        vec![(serde_json::json!({}), pending)]
    } else {
        pending
            .into_iter()
            .map(|path| {
                // A prefix also clears the page's query-string copies, such as
                // `/about/?utm_source=news`. For `/` it would clear the whole site.
                let body = if path == "/" {
                    serde_json::json!({ "path": path })
                } else {
                    serde_json::json!({ "prefix": path })
                };
                (body, vec![path])
            })
            .collect()
    };

    for (body, paths) in requests {
        let response = client::post(&url).token(token).json(body).await;
        match response {
            Ok(response) if response.successful() => {
                for path in &paths {
                    db::table("page_purges")
                        .filter(db::col("path").eq(path.as_str()))
                        .delete()
                        .await?;
                }
            }
            Ok(response) => {
                tracing::warn!(
                    status = response.status().as_u16(),
                    "Laravel Cloud refused an edge cache purge"
                );
            }
            Err(error) => tracing::warn!(%error, "couldn't reach Laravel Cloud to purge its edge cache"),
        }
    }
    Ok(())
}

/// The head tags of a public page.
#[derive(Serialize)]
struct Head {
    title: String,
    description: Option<String>,
    canonical: Option<String>,
    noindex: bool,
}

/// A page before rendering: which React page in `resources/js/site/pages` draws
/// it, with what props.
pub struct Draft {
    status: u16,
    page: &'static str,
    props: Value,
    /// Shortcodes the content uses that have no renderer.
    unrendered: BTreeSet<String>,
}

impl Draft {
    fn new(status: u16, page: &'static str, props: impl Serialize) -> laravel::Result<Self> {
        Ok(Self {
            status,
            page,
            props: serde_json::to_value(props)?,
            unrendered: BTreeSet::new(),
        })
    }
}

#[derive(Deserialize)]
struct Drawn {
    pages: Vec<DrawnPage>,
}

#[derive(Deserialize)]
struct DrawnPage {
    html: String,
    unrendered: Vec<String>,
}

/// Renders drafts to HTML with React, in one Node process for all of them.
async fn draw(site: &Site, drafts: Vec<Draft>) -> laravel::Result<Vec<Page>> {
    if drafts.is_empty() {
        return Ok(Vec::new());
    }
    let input = json!({
        "blocks": BlockData::load(site).await?,
        "pages": drafts.iter().map(|d| json!({ "path": "", "page": d.page, "props": d.props })).collect::<Vec<_>>(),
    });
    let result = Process::new(["node", RENDERER])
        .input(serde_json::to_vec(&input)?)
        .timeout(10.minutes())
        .run()
        .await?
        .ensure_successful()?;
    let drawn: Drawn = serde_json::from_slice(result.output_bytes())?;
    Ok(drafts
        .into_iter()
        .zip(drawn.pages)
        .map(|(draft, drawn)| {
            let mut unrendered = draft.unrendered;
            unrendered.extend(drawn.unrendered);
            let unrendered = unrendered.into_iter().collect::<Vec<_>>().join(", ");
            Page {
                status: draft.status,
                html: drawn.html,
                unrendered: Some(unrendered).filter(|u| !u.is_empty()),
            }
        })
        .collect())
}

async fn draw_one(site: &Site, draft: Draft) -> laravel::Result<Page> {
    Ok(draw(site, vec![draft]).await?.remove(0))
}

/// The front page, rendered.
pub async fn home(site: &Site) -> laravel::Result<Page> {
    draw_one(site, home_draft(site).await?).await
}

/// An entry's page, rendered.
pub async fn entry(site: &Site, entry: Entry) -> laravel::Result<Page> {
    draw_one(site, entry_draft(site, entry).await?).await
}

/// The page for URLs with nothing on them, as last rendered.
pub async fn not_found(site: &Site) -> laravel::Result<Page> {
    match Page::stored(NOT_FOUND).await? {
        Some(page) => Ok(page),
        None => draw_one(site, not_found_draft(site)?).await,
    }
}

/// The front page: WordPress's static front page, or the latest posts.
async fn home_draft(site: &Site) -> laravel::Result<Draft> {
    match site.front_page_id {
        Some(id) => match Entry::published(id).await? {
            Some(entry) => entry_draft(site, entry).await,
            None => not_found_draft(site),
        },
        None => {
            let head = Head {
                title: site.name.clone(),
                description: None,
                canonical: Some(absolute("/")),
                noindex: false,
            };
            posts_draft(site, head).await
        }
    }
}

/// An entry's page, or the latest posts when the entry is the posts page.
async fn entry_draft(site: &Site, entry: Entry) -> laravel::Result<Draft> {
    let url = site.url(entry.id, entry.path.as_deref().unwrap_or_default());
    if Some(entry.id) == site.posts_page_id {
        return posts_draft(site, entry_head(site, &entry, &url)).await;
    }

    let gallery_ids = gallery_ids(&entry.content);
    let mut wanted = gallery_ids.clone();
    wanted.extend(entry.featured_media_id);
    let media = Media::for_entry(entry.id, &wanted).await?;
    let attached: Vec<i64> = media
        .iter()
        .filter(|m| !gallery_ids.contains(&m.id))
        .map(|m| m.id)
        .collect();
    let images: HashMap<i64, Image> = media
        .iter()
        .map(|m| {
            let image = Image {
                url: site.media_url(&m.file),
                alt: m.alt.clone(),
                width: m.width,
                height: m.height,
            };
            (m.id, image)
        })
        .collect();
    let prepared = render::prepare(
        &entry.content,
        &Context {
            images: &images,
            attached: &attached,
        },
    );
    let featured = entry
        .featured_media_id
        .and_then(|id| images.get(&id))
        .map(|image| FeaturedImage {
            url: image.url.clone(),
            alt: image.alt.clone(),
        });

    let comments = if entry.kind == "post" {
        comments(entry.id).await?
    } else {
        Vec::new()
    };
    let comments: Vec<_> = comments
        .iter()
        .map(|c| CommentProps {
            author_name: &c.author_name,
            date: c.created_at.map(|at| at.format("%B %-d, %Y")).unwrap_or_default(),
            // Commenters write limited HTML, which WordPress filters the same way.
            html: format!("<p>{}</p>", ammonia::clean(&c.content).replace('\n', "<br>")),
        })
        .collect();

    let head = entry_head(site, &entry, &url);
    let date = (entry.kind == "post").then(|| entry.date()).flatten();
    let mut draft = Draft::new(
        200,
        "entry",
        json!({
            "head": head,
            "site": site,
            "entry": {
                "id": entry.id, "kind": entry.kind, "title": entry.title, "url": url,
                "date": entry.date(), "datetime": entry.published_at.map(blocks::iso8601),
            },
            "date": date,
            "featured": featured,
            "content": prepared.content,
            "comments": comments,
        }),
    )?;
    draft.unrendered = prepared.unrendered;
    Ok(draft)
}

/// An entry's head tags, with Yoast's title and description templates filled in:
/// the entry's own, else the site's default for its type.
fn entry_head(site: &Site, entry: &Entry, url: &str) -> Head {
    let entry_date = entry.date();
    let vars = seo::Vars {
        separator: seo::separator(site.seo.get("seo_separator").map(String::as_str).unwrap_or_default()),
        title: &entry.title,
        sitename: &site.name,
        sitedesc: &site.tagline,
        date: entry_date.as_deref(),
    };
    let template = |own: &Option<String>, setting: &str| {
        own.as_deref()
            .filter(|t| !t.is_empty())
            .or_else(|| site.seo.get(&format!("{setting}_{}", entry.kind)).map(String::as_str))
            .map(|template| seo::fill(template, &vars))
            .filter(|filled| !filled.is_empty())
    };
    Head {
        title: template(&entry.seo_title, "seo_title")
            .unwrap_or_else(|| format!("{} {} {}", entry.title, vars.separator, site.name)),
        description: template(&entry.seo_description, "seo_description"),
        canonical: Some(
            entry
                .seo_canonical
                .clone()
                .filter(|c| !c.is_empty())
                .unwrap_or_else(|| absolute(url)),
        ),
        noindex: entry.seo_noindex,
    }
}

fn not_found_draft(site: &Site) -> laravel::Result<Draft> {
    let head = Head {
        title: format!("Page not found - {}", site.name),
        description: None,
        canonical: None,
        noindex: false,
    };
    Draft::new(404, "not_found", json!({ "head": head, "site": site }))
}

#[derive(Serialize)]
struct FeaturedImage {
    url: String,
    alt: String,
}

#[derive(db::FromRow)]
struct Comment {
    author_name: String,
    content: String,
    created_at: Option<laravel::time::Timestamp>,
}

#[derive(Serialize)]
struct CommentProps<'a> {
    author_name: &'a str,
    date: String,
    html: String,
}

#[derive(Serialize)]
struct PostSummary {
    title: String,
    url: String,
    date: Option<String>,
}

/// The latest posts, on the front page or the posts page, with `head` naming the page.
async fn posts_draft(site: &Site, head: Head) -> laravel::Result<Draft> {
    let posts: Vec<PostSummary> = Entry::latest_posts(10)
        .await?
        .into_iter()
        .map(|post| PostSummary {
            url: site.url(post.id, post.path.as_deref().unwrap_or_default()),
            date: post.date(),
            title: post.title,
        })
        .collect();
    Draft::new(200, "posts", json!({ "head": head, "site": site, "posts": posts }))
}

/// A URL path on the site's own host: the request's during a request, and
/// `APP_URL`'s when pages render outside one.
fn absolute(path: &str) -> String {
    // Joined by hand, since the framework drops the trailing slash from a
    // relative path, and WordPress's URLs keep it.
    format!("{}{path}", laravel::url::to("/").trim_end_matches('/'))
}

async fn comments(entry_id: i64) -> laravel::Result<Vec<Comment>> {
    db::query!(
        "SELECT author_name, content, created_at FROM comments
         WHERE entry_id = {entry_id} AND status = 'approved' AND type = 'comment' ORDER BY created_at"
    )
    .select_as()
    .await
}

fn gallery_ids(content: &str) -> Vec<i64> {
    let pattern = Regex::new(r#"\[gallery[^\]]*\bids=["']?([\d,\s]+)"#).unwrap();
    pattern
        .captures_iter(content)
        .flat_map(|c| {
            c[1].split(',')
                .filter_map(|id| id.trim().parse().ok())
                .collect::<Vec<_>>()
        })
        .collect()
}
