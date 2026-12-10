//! Public pages, rendered when content changes instead of on every request.
//!
//! `refresh` renders every public URL, stores the pages whose HTML changed and asks
//! Laravel Cloud to purge their edge-cached copies. Requests serve the stored HTML,
//! so a page leaves the edge cache only when it really changed.

use std::collections::{BTreeMap, HashMap};

use laravel::db::{self, values};
use laravel::http::client;
use laravel::prelude::*;
use laravel::time::Dates;
use laravel::view::Html;
use regex::Regex;
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::render::{self, Context, Image};
use super::{Entry, Media, Site};
use crate::config::services::Cloud;

/// More stale paths than this purge the whole environment in one call.
const PURGE_EVERYTHING_ABOVE: usize = 50;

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
    let mut pages = BTreeMap::new();
    pages.insert("/".to_owned(), home(&site).await?);
    for entry in Entry::public().await? {
        let url = site.url(entry.id, entry.path.as_deref().unwrap_or_default());
        // The static front page answers on `/`, which `home` rendered.
        if url != "/" {
            pages.insert(url, self::entry(&site, entry).await?);
        }
    }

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

/// The front page: WordPress's static front page, or the latest posts.
pub async fn home(site: &Site) -> laravel::Result<Page> {
    match site.front_page_id {
        Some(id) => match Entry::published(id).await? {
            Some(entry) => self::entry(site, entry).await,
            None => not_found(site),
        },
        None => posts(site, "/").await,
    }
}

/// An entry's page, or the latest posts when the entry is the posts page.
pub async fn entry(site: &Site, entry: Entry) -> laravel::Result<Page> {
    let url = site.url(entry.id, entry.path.as_deref().unwrap_or_default());
    if Some(entry.id) == site.posts_page_id {
        return posts(site, &url).await;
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
    let rendered = render::render(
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
    let comment_html: Vec<String> = comments
        .iter()
        .map(|c| {
            let date = c.created_at.map(|at| at.format("%B %-d, %Y")).unwrap_or_default();
            format!(
                "<p class=\"comment-meta\"><strong>{}</strong> <time>{date}</time></p><p>{}</p>",
                render::escape(&c.author_name),
                // Commenters write limited HTML, which WordPress filters the same way.
                ammonia::clean(&c.content).replace('\n', "<br>")
            )
        })
        .collect();

    let head = Head {
        title: match entry.seo_title.as_deref().filter(|t| !t.is_empty()) {
            Some(title) => title.to_owned(),
            None => format!("{} - {}", entry.title, site.name),
        },
        description: entry.seo_description.clone().filter(|d| !d.is_empty()),
        canonical: Some(
            entry
                .seo_canonical
                .clone()
                .filter(|c| !c.is_empty())
                .unwrap_or_else(|| absolute(&url)),
        ),
        noindex: entry.seo_noindex,
    };
    let unrendered = rendered.unrendered.iter().cloned().collect::<Vec<_>>().join(", ");
    let date = (entry.kind == "post").then(|| entry.date()).flatten();
    let html = view(
        "entries.show",
        EntryPage {
            head,
            site,
            entry: &entry,
            date,
            featured,
            comments,
        },
    )
    // Entry content comes from the site's editors, as WordPress's does.
    .with_html("content", Html::raw(rendered.html))
    .with_html("comment_list", Html::raw(comment_html.join("\n")))
    .render()?;
    Ok(Page {
        status: 200,
        html: html.into_string(),
        unrendered: Some(unrendered).filter(|u| !u.is_empty()),
    })
}

pub fn not_found(site: &Site) -> laravel::Result<Page> {
    let head = Head {
        title: format!("Page not found - {}", site.name),
        description: None,
        canonical: None,
        noindex: false,
    };
    let html = view("entries.not_found", data! { head, site }).render()?;
    Ok(Page {
        status: 404,
        html: html.into_string(),
        unrendered: None,
    })
}

#[derive(Serialize)]
struct EntryPage<'a> {
    head: Head,
    site: &'a Site,
    entry: &'a Entry,
    date: Option<String>,
    featured: Option<FeaturedImage>,
    comments: Vec<Comment>,
}

#[derive(Serialize)]
struct FeaturedImage {
    url: String,
    alt: String,
}

#[derive(db::FromRow, Serialize)]
struct Comment {
    author_name: String,
    #[serde(skip)]
    content: String,
    #[serde(skip)]
    created_at: Option<laravel::time::Timestamp>,
}

#[derive(Serialize)]
struct PostSummary {
    title: String,
    url: String,
    date: Option<String>,
}

async fn posts(site: &Site, url: &str) -> laravel::Result<Page> {
    let posts: Vec<PostSummary> = Entry::latest_posts(10)
        .await?
        .into_iter()
        .map(|post| PostSummary {
            url: site.url(post.id, post.path.as_deref().unwrap_or_default()),
            date: post.date(),
            title: post.title,
        })
        .collect();
    let head = Head {
        title: site.name.clone(),
        description: None,
        canonical: Some(absolute(url)),
        noindex: false,
    };
    let html = view("entries.index", data! { head, site, posts }).render()?;
    Ok(Page {
        status: 200,
        html: html.into_string(),
        unrendered: None,
    })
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
