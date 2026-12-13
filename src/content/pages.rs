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
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::blocks::{self, BlockData};
use super::render::{self, Context, Image};
use super::seo;
use super::{Entry, Listed, Media, Site, term_path};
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
    /// The page's other Query Loop pages, by query string such as `query-1-page=2`.
    pub variants: Vec<(String, Page)>,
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
            variants: Vec::new(),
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
    if site.pretty {
        drafts.extend(archives(&site).await?);
    }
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
    let mut pages = BTreeMap::new();
    for (path, mut page) in paths
        .into_iter()
        .zip(draw(&site, drafts.into_values().collect(), None).await?)
    {
        // A Query Loop's other pages are stored on the page's URL with their query string.
        for (query, variant) in std::mem::take(&mut page.variants) {
            let separator = if path.contains('?') { '&' } else { '?' };
            pages.insert(format!("{path}{separator}{query}"), variant);
        }
        pages.insert(path, page);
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

/// Laravel Cloud answers a repeat of the same purge within about a minute with
/// 200 and then drops it, so a page changed twice in that time would stay stale.
/// A purge is sent again only after this many seconds.
const REPEAT_PURGE_AFTER: i64 = 65;

/// Purges the pages still waiting for it, such as ones held back because the same
/// purge went out less than a minute ago. The schedule runs it every minute.
pub async fn purge_pending() -> laravel::Result<()> {
    purge(&laravel::config().section::<Cloud>().clone()).await
}

/// Purges every pending path from Cloud's edge cache. A path whose purge failed,
/// or went out less than a minute ago, stays pending for the next try.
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

    let requests: Vec<(Value, Vec<String>)> = if pending.len() > PURGE_EVERYTHING_ABOVE {
        vec![(json!({}), pending)]
    } else {
        pending
            .into_iter()
            .map(|path| {
                // A prefix also clears the page's query-string copies, such as
                // `/about/?utm_source=news`. For `/` it would clear the whole site.
                let body = if path == "/" {
                    json!({ "path": path })
                } else {
                    json!({ "prefix": path })
                };
                (body, vec![path])
            })
            .collect()
    };

    for (body, paths) in requests {
        // Cloud drops a repeat of the same request body, so that's what is timed.
        let key = format!("edge-purge:{}", hex::encode(Sha256::digest(body.to_string())));
        let now = laravel::now().timestamp().as_second();
        let sent: Option<i64> = laravel::cache::get(&key).await?;
        if sent.is_some_and(|at| now - at < REPEAT_PURGE_AFTER) {
            continue;
        }
        // The paths leave the queue before the request, so a change while it's in
        // flight queues them again instead of being cleared by its success.
        for path in &paths {
            db::table("page_purges")
                .filter(db::col("path").eq(path.as_str()))
                .delete()
                .await?;
        }
        let succeeded = match client::post(&url).token(token).json(body).await {
            Ok(response) if response.successful() => true,
            Ok(response) => {
                tracing::warn!(
                    status = response.status().as_u16(),
                    "Laravel Cloud refused an edge cache purge"
                );
                false
            }
            Err(error) => {
                tracing::warn!(%error, "couldn't reach Laravel Cloud to purge its edge cache");
                false
            }
        };
        if succeeded {
            laravel::cache::put(&key, now, 10.minutes()).await?;
        } else {
            let rows: Vec<_> = paths.iter().map(|path| values! { path: path.as_str() }).collect();
            db::table("page_purges").upsert(rows, ["path"], ["path"]).await?;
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
    variants: Vec<Variant>,
}

#[derive(Deserialize)]
struct Variant {
    query: String,
    html: String,
}

/// Renders drafts to HTML with React, in one Node process for all of them.
/// `only` limits the posts and pages sent with them, for a page drawn on each request.
async fn draw(site: &Site, drafts: Vec<Draft>, only: Option<&[i64]>) -> laravel::Result<Vec<Page>> {
    if drafts.is_empty() {
        return Ok(Vec::new());
    }
    let input = json!({
        "blocks": BlockData::load(site, only).await?,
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
            let unrendered = Some(unrendered.into_iter().collect::<Vec<_>>().join(", ")).filter(|u| !u.is_empty());
            let variants = drawn
                .variants
                .into_iter()
                .map(|variant| {
                    let page = Page {
                        status: draft.status,
                        html: variant.html,
                        unrendered: unrendered.clone(),
                        variants: Vec::new(),
                    };
                    (variant.query, page)
                })
                .collect();
            Page {
                status: draft.status,
                html: drawn.html,
                unrendered,
                variants,
            }
        })
        .collect())
}

async fn draw_one(site: &Site, draft: Draft) -> laravel::Result<Page> {
    Ok(draw(site, vec![draft], None).await?.remove(0))
}

/// The front page, rendered.
pub async fn home(site: &Site) -> laravel::Result<Page> {
    draw_one(site, home_draft(site).await?).await
}

/// An entry's page, rendered.
pub async fn entry(site: &Site, entry: Entry) -> laravel::Result<Page> {
    draw_one(site, entry_draft(site, entry).await?).await
}

/// A page of search results, rendered for each request, or `None` past the last
/// page, which WordPress doesn't find. Blank terms list every entry, as in WordPress.
pub async fn search(site: &Site, terms: &str, page: u64) -> laravel::Result<Option<Page>> {
    let found = crate::models::Entry::search(terms)
        .paginate(site.posts_per_page as u64)
        .page(page)
        .await?;
    let pages = found.last_page();
    if page > pages {
        return Ok(None);
    }
    let ids: Vec<i64> = found.items().iter().map(|entry| entry.id).collect();
    let query: String = form_urlencoded::Serializer::new(String::new())
        .append_pair("s", terms)
        .finish();
    let url = |page: u64| match (page, site.pretty) {
        (1, _) => format!("/?{query}"),
        (page, true) => format!("{}?{query}", site.path_url(&format!("page/{page}"))),
        (page, false) => format!("/?{query}&paged={page}"),
    };
    let of = usize::try_from(pages).unwrap_or(1);
    let vars = seo::Vars {
        searchphrase: Some(terms),
        page: Some((usize::try_from(page).unwrap_or(1), of)),
        ..vars(site, terms)
    };
    // Yoast's default when the site has no template of its own.
    let template = site.seo.get("seo_title_search").map_or(
        "You searched for %%searchphrase%% %%page%% %%sep%% %%sitename%%",
        String::as_str,
    );
    let head = Head {
        title: seo::fill(template, &vars),
        description: None,
        canonical: None,
        noindex: true,
    };
    let draft = Draft::new(
        200,
        "search",
        json!({
            "head": head, "site": site, "query": terms, "posts": ids, "total": found.total(),
            "previous": (page > 1).then(|| url(page - 1)),
            "next": (page < pages).then(|| url(page + 1)),
        }),
    )?;
    Ok(Some(draw(site, vec![draft], Some(&ids)).await?.remove(0)))
}

/// A short page that tells a visitor what happened, such as after posting a
/// comment, rendered for each request. `html` is the message, as HTML.
pub async fn message(site: &Site, status: u16, title: &str, html: &str) -> laravel::Result<Page> {
    let head = Head {
        title: format!("{title} - {}", site.name),
        description: None,
        canonical: None,
        noindex: true,
    };
    let draft = Draft::new(
        status,
        "message",
        json!({ "head": head, "site": site, "title": title, "html": html }),
    )?;
    Ok(draw(site, vec![draft], Some(&[])).await?.remove(0))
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
            let posts = Listed::all().await?;
            let mut pages = listing(site, "", &posts.iter().collect::<Vec<_>>(), None, |page| {
                home_head(site, page)
            });
            Ok(pages.remove(0).1)
        }
    }
}

fn home_head(site: &Site, page: Option<(usize, usize)>) -> Head {
    let vars = seo::Vars {
        page,
        ..vars(site, &site.name)
    };
    Head {
        title: seo::fill("%%sitename%% %%page%%", &vars),
        description: None,
        canonical: None,
        noindex: false,
    }
}

/// An entry's page, or the latest posts when the entry is the posts page.
async fn entry_draft(site: &Site, entry: Entry) -> laravel::Result<Draft> {
    let url = site.url(entry.id, entry.path.as_deref().unwrap_or_default());
    if Some(entry.id) == site.posts_page_id {
        let posts = Listed::all().await?;
        let path = entry.path.clone().unwrap_or_default();
        let mut pages = listing(site, &path, &posts.iter().collect::<Vec<_>>(), None, |page| {
            entry_head(site, &entry, page)
        });
        return Ok(pages.remove(0).1);
    }

    let gallery_ids = gallery_ids(&entry.content);
    let mut wanted = gallery_ids.clone();
    wanted.extend(entry.featured_media_id);
    wanted.extend(render::content_image_ids(&entry.content));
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
                sources: m.sources(),
            };
            (m.id, image)
        })
        .collect();
    // The starter layouts show the featured image above the content, so it's
    // the first image the page loads.
    let featured_media = entry.featured_media_id.and_then(|id| media.iter().find(|m| m.id == id));
    let prepared = render::prepare(
        &entry.content,
        &Context {
            images: &images,
            attached: &attached,
            uploads_url: &site.uploads_url,
            featured: featured_media.and_then(|m| m.width.zip(m.height)),
        },
    );
    let featured = featured_media.map(|m| {
        let mut shown = m.shown(site);
        shown.priority = m
            .width
            .zip(m.height)
            .is_some_and(|(w, h)| w * h >= render::PRIORITY_PIXELS);
        shown
    });

    let loaded = comments(entry.id).await?;
    let comments: Vec<_> = loaded
        .iter()
        .map(|c| CommentProps {
            id: c.id,
            parent: c.parent_id.filter(|id| *id > 0),
            author_name: &c.author_name,
            author_url: &c.author_url,
            author_login: c.author_login.as_deref(),
            by_post_author: c.user_id.is_some() && c.user_id == entry.author_id,
            date: c.created_at.map(|at| site.date(at)).unwrap_or_default(),
            datetime: c.created_at.map(|at| site.iso8601(at)),
            // Commenters write limited HTML, which WordPress filters the same way.
            html: autop(&ammonia::clean(&c.content)),
        })
        .collect();

    // Where its comment form posts, when it takes comments.
    let respond = entry
        .takes_comments(site)
        .then(|| json!({ "action": "/-/comments", "entry": entry.id, "url": url, "required": site.comments.require_name_email }));

    let head = entry_head(site, &entry, None);
    let entry_date = entry.published_at.map(|at| site.date(at));
    let date = entry_date.clone().filter(|_| entry.kind == "post");
    let mut draft = Draft::new(
        200,
        "entry",
        json!({
            "head": head,
            "site": site,
            "entry": {
                "id": entry.id, "kind": entry.kind, "title": entry.title, "url": url, "template": entry.template,
                "date": entry_date, "datetime": entry.published_at.map(|at| site.iso8601(at)),
            },
            "date": date,
            "featured": featured,
            "content": prepared.content,
            "comments": comments,
            "respond": respond,
        }),
    )?;
    draft.unrendered = prepared.unrendered;
    Ok(draft)
}

/// An entry's head tags, with Yoast's title and description templates filled in:
/// the entry's own, else the site's default for its type. `page` says which page
/// of the latest posts this is, on the posts page.
fn entry_head(site: &Site, entry: &Entry, page: Option<(usize, usize)>) -> Head {
    let entry_date = entry.published_at.map(|at| site.date(at));
    let vars = seo::Vars {
        date: entry_date.as_deref(),
        page,
        ..vars(site, &entry.title)
    };
    let template = |own: &Option<String>, setting: &str| {
        own.as_deref()
            .filter(|t| !t.is_empty())
            .or_else(|| site.seo.get(&format!("{setting}_{}", entry.kind)).map(String::as_str))
            .map(|template| seo::fill(template, &vars))
            .filter(|filled| !filled.is_empty())
    };
    let url = site.url(entry.id, entry.path.as_deref().unwrap_or_default());
    let canonical = entry.seo_canonical.clone().filter(|c| !c.is_empty());
    Head {
        title: template(&entry.seo_title, "seo_title").unwrap_or_else(|| seo::fill(DEFAULT_TITLE, &vars)),
        description: template(&entry.seo_description, "seo_description"),
        canonical: Some(canonical.unwrap_or_else(|| absolute(&url))),
        noindex: entry.seo_noindex,
    }
}

/// Titles without a Yoast template, such as `About | Acme`.
const DEFAULT_TITLE: &str = "%%title%% %%page%% %%sep%% %%sitename%%";

/// The template values every page has, with `title` naming the page.
fn vars<'a>(site: &'a Site, title: &'a str) -> seo::Vars<'a> {
    seo::Vars {
        separator: seo::separator(site.seo.get("seo_separator").map(String::as_str).unwrap_or_default()),
        title,
        sitename: &site.name,
        sitedesc: &site.tagline,
        date: None,
        term_title: None,
        term_description: None,
        page: None,
        searchphrase: None,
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

#[derive(db::FromRow)]
struct Comment {
    id: i64,
    parent_id: Option<i64>,
    user_id: Option<i64>,
    author_name: String,
    author_url: String,
    author_login: Option<String>,
    content: String,
    created_at: Option<laravel::time::Timestamp>,
}

/// An approved comment, which layouts and the comment blocks thread by `parent`.
#[derive(Serialize)]
struct CommentProps<'a> {
    id: i64,
    parent: Option<i64>,
    author_name: &'a str,
    author_url: &'a str,
    /// The commenter's login, when they're a user of the site.
    author_login: Option<&'a str>,
    by_post_author: bool,
    date: String,
    datetime: Option<String>,
    html: String,
}

/// What an archive lists, shown above its posts, such as `Category: News`.
#[derive(Serialize)]
struct Archive {
    label: &'static str,
    name: String,
    /// The term's description, as HTML.
    description: Option<String>,
}

/// The pages of a list of posts, by URL: the first on `base`, such as
/// `category/news`, and the rest on `base/page/2` and on, as WordPress pages them.
/// `head` names each page, given which page it is of how many.
fn listing(
    site: &Site,
    base: &str,
    posts: &[&Listed],
    archive: Option<&Archive>,
    head: impl Fn(Option<(usize, usize)>) -> Head,
) -> Vec<(String, Draft)> {
    let chunks: Vec<&[&Listed]> = match posts.is_empty() {
        true => vec![&[]],
        false => posts.chunks(site.posts_per_page).collect(),
    };
    let of = chunks.len();
    let url = |page: usize| match (page, base) {
        (1, "") => "/".to_owned(),
        (1, base) => site.path_url(base),
        (page, "") => site.path_url(&format!("page/{page}")),
        (page, base) => site.path_url(&format!("{base}/page/{page}")),
    };
    chunks
        .into_iter()
        .enumerate()
        .filter_map(|(index, chunk)| {
            let page = index + 1;
            let mut head = head(Some((page, of)));
            head.canonical = head.canonical.or_else(|| Some(absolute(&url(page))));
            if page > 1 {
                // Later pages are their own pages, even where the first names another canonical.
                head.canonical = Some(absolute(&url(page)));
            }
            let props = json!({
                "head": head, "site": site, "posts": chunk.iter().map(|post| post.id).collect::<Vec<_>>(), "archive": archive,
                "newer": (page > 1).then(|| url(page - 1)),
                "older": (page < of).then(|| url(page + 1)),
            });
            Some((url(page), Draft::new(200, "archive", props).ok()?))
        })
        .collect()
}

#[derive(db::FromRow)]
struct ArchiveTerm {
    id: i64,
    taxonomy: String,
    name: String,
    slug: String,
    description: String,
    parent_id: Option<i64>,
}

#[derive(db::FromRow)]
struct Tagged {
    entry_id: i64,
    term_id: i64,
}

/// Every page that lists posts, except the first page of the front page or the
/// posts page, which `home_draft` and `entry_draft` draw: their later pages, and
/// each category, tag, year, month and day that has a post. Archives with no
/// posts have no page, so they're not found, as in WordPress.
async fn archives(site: &Site) -> laravel::Result<Vec<(String, Draft)>> {
    let posts = Listed::all().await?;
    let all: Vec<&Listed> = posts.iter().collect();
    let mut drafts = Vec::new();

    let posts_page = match site.posts_page_id {
        Some(id) => Entry::published(id).await?.filter(|entry| entry.path.is_some()),
        None => None,
    };
    if let Some(entry) = &posts_page {
        let path = entry.path.clone().unwrap_or_default();
        drafts.extend(
            listing(site, &path, &all, None, |page| entry_head(site, entry, page))
                .into_iter()
                .skip(1),
        );
    } else if site.front_page_id.is_none() {
        drafts.extend(
            listing(site, "", &all, None, |page| home_head(site, page))
                .into_iter()
                .skip(1),
        );
    }

    let terms: Vec<ArchiveTerm> = db::query!(
        "SELECT id, taxonomy, name, slug, description, parent_id FROM terms
         WHERE taxonomy IN ('category', 'post_tag') ORDER BY id"
    )
    .select_as()
    .await?;
    let tagged: Vec<Tagged> = db::query!("SELECT entry_id, term_id FROM entry_terms")
        .select_as()
        .await?;
    let position: HashMap<i64, usize> = posts.iter().enumerate().map(|(i, post)| (post.id, i)).collect();
    let parents: HashMap<i64, Option<i64>> = terms.iter().map(|t| (t.id, t.parent_id)).collect();
    // A category lists its subcategories' posts too, as WordPress's does.
    let mut listed_in: HashMap<i64, BTreeSet<usize>> = HashMap::new();
    for row in &tagged {
        let Some(&index) = position.get(&row.entry_id) else {
            continue;
        };
        let mut term = Some(row.term_id);
        let mut depth = 0;
        while let Some(id) = term.filter(|_| depth < 20) {
            if !parents.contains_key(&id) {
                break;
            }
            listed_in.entry(id).or_default().insert(index);
            let is_category = terms.iter().any(|t| t.id == id && t.taxonomy == "category");
            term = parents[&id].filter(|_| is_category);
            depth += 1;
        }
    }

    for taxonomy in ["category", "post_tag"] {
        let of_taxonomy: Vec<&ArchiveTerm> = terms.iter().filter(|t| t.taxonomy == taxonomy).collect();
        let slugs: HashMap<i64, (&str, Option<i64>)> = of_taxonomy
            .iter()
            .map(|t| (t.id, (t.slug.as_str(), t.parent_id)))
            .collect();
        let (base, label) = match taxonomy {
            "category" => (&site.category_base, "Category"),
            _ => (&site.tag_base, "Tag"),
        };
        for term in of_taxonomy {
            let Some(indexes) = listed_in.get(&term.id) else {
                continue;
            };
            let listed: Vec<&Listed> = indexes.iter().map(|&i| &posts[i]).collect();
            let description = blocks::plain_text(&term.description);
            let archive = Archive {
                label,
                name: term.name.clone(),
                description: Some(&term.description)
                    .filter(|d| !d.trim().is_empty())
                    .map(|d| format!("<p>{}</p>", ammonia::clean(d.trim()))),
            };
            let head = |page| {
                let vars = seo::Vars {
                    term_title: Some(&term.name),
                    term_description: Some(&description),
                    page,
                    ..vars(site, &term.name)
                };
                archive_head(site, taxonomy, &vars)
            };
            drafts.extend(listing(
                site,
                &term_path(base, term.id, &slugs),
                &listed,
                Some(&archive),
                head,
            ));
        }
    }

    // Years, months and days in the site's time zone, as WordPress dates posts.
    let mut dates: BTreeMap<(String, &'static str), (String, Vec<&Listed>)> = BTreeMap::new();
    for post in &posts {
        let Some(at) = post.published_at else { continue };
        let local = site.local(at);
        for (format, label, name) in [
            ("%Y", "Year", "%Y"),
            ("%Y/%m", "Month", "%B %Y"),
            ("%Y/%m/%d", "Day", "%B %-d, %Y"),
        ] {
            let path = format!("{}{}", site.date_base, local.strftime(format));
            let entry = dates
                .entry((path, label))
                .or_insert_with(|| (local.strftime(name).to_string(), Vec::new()));
            entry.1.push(post);
        }
    }
    for ((path, label), (name, listed)) in dates {
        let archive = Archive {
            label,
            name: name.clone(),
            description: None,
        };
        let head = |page| {
            let vars = seo::Vars {
                date: Some(&name),
                page,
                ..vars(site, &name)
            };
            archive_head(site, "date", &vars)
        };
        drafts.extend(listing(site, &path, &listed, Some(&archive), head));
    }
    Ok(drafts)
}

/// An archive's head tags, from Yoast's template for its kind: `category`,
/// `post_tag` or `date`.
fn archive_head(site: &Site, kind: &str, vars: &seo::Vars<'_>) -> Head {
    let template = |setting: &str| {
        site.seo
            .get(&format!("{setting}_{kind}"))
            .map(|template| seo::fill(template, vars))
            .filter(|filled| !filled.is_empty())
    };
    Head {
        title: template("seo_title").unwrap_or_else(|| seo::fill(DEFAULT_TITLE, vars)),
        description: template("seo_description"),
        canonical: None,
        noindex: false,
    }
}

/// A URL path on the site's own host: the request's during a request, and
/// `APP_URL`'s when pages render outside one.
pub fn absolute(path: &str) -> String {
    // Joined by hand, since the framework drops the trailing slash from a
    // relative path, and WordPress's URLs keep it.
    format!("{}{path}", laravel::url::to("/").trim_end_matches('/'))
}

async fn comments(entry_id: i64) -> laravel::Result<Vec<Comment>> {
    db::query!(
        "SELECT c.id, c.parent_id, c.user_id, c.author_name, c.author_url, u.login AS author_login, c.content,
                c.created_at
         FROM comments c LEFT JOIN users u ON u.id = c.user_id
         WHERE c.entry_id = {entry_id} AND c.status = 'approved' AND c.type = 'comment' ORDER BY c.created_at, c.id"
    )
    .select_as()
    .await
}

/// Text as WordPress's `wpautop` writes a comment: paragraphs at blank lines, and
/// `<br />` at single line breaks.
fn autop(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    Regex::new(r"\n\s*\n")
        .unwrap()
        .split(text.trim())
        .filter(|p| !p.trim().is_empty())
        .map(|p| format!("<p>{}</p>\n", p.trim().replace('\n', "<br />\n")))
        .collect()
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
