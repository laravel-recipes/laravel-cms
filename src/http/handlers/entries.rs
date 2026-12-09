use std::collections::HashMap;

use laravel::db;
use laravel::head::{self, Head};
use laravel::http::{Request, Response};
use laravel::prelude::*;
use laravel::time::Dates;
use laravel::view::Html;
use regex::Regex;
use serde::Serialize;

use crate::content::render::{self, Context, Image};
use crate::content::{Entry, Media, Site};

/// The front page: WordPress's static front page, or the latest posts.
pub async fn home(request: Request) -> laravel::Result<Response> {
    let site = Site::load().await?;
    match site.front_page_id {
        Some(id) => match Entry::published(id).await? {
            Some(entry) => page(&site, entry, origin(&request)).await,
            None => not_found(&site),
        },
        None => posts(&site).await,
    }
}

/// Any other URL: a redirect, an entry at that path, or a 404, in WordPress's order.
pub async fn show(request: Request) -> laravel::Result<Response> {
    let site = Site::load().await?;
    let requested = request.path();
    if let Some(redirect) = redirect(requested).await? {
        return Ok(redirect);
    }

    let path = requested.trim_matches('/');
    let Some(entry) = Entry::published_at_path(path).await? else {
        return not_found(&site);
    };
    // WordPress answers each page on one URL and sends the others to it.
    let canonical = site.url(entry.id, path);
    if requested != canonical {
        return Ok(Redirect::to(canonical).permanent().into_response());
    }
    if Some(entry.id) == site.posts_page_id {
        return posts(&site).await;
    }
    page(&site, entry, origin(&request)).await
}

/// `https://example.com` for a request to `https://example.com/about/`.
fn origin(request: &Request) -> String {
    let url = request.url();
    let host_end = url.find("://").map_or(0, |scheme| scheme + 3);
    let path_start = url[host_end..].find('/').map_or(url.len(), |slash| host_end + slash);
    url[..path_start].to_owned()
}

#[derive(Serialize)]
struct Page<'a> {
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

async fn page(site: &Site, entry: Entry, origin: String) -> laravel::Result<Response> {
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

    head::merge(seo(site, &entry, &origin));
    let unrendered = rendered.unrendered.iter().cloned().collect::<Vec<_>>().join(", ");
    let date = (entry.kind == "post").then(|| entry.date()).flatten();
    let view = view(
        "entries.show",
        Page {
            site,
            entry: &entry,
            date,
            featured,
            comments,
        },
    )
    // Entry content comes from the site's editors, as WordPress's does.
    .with_html("content", Html::raw(rendered.html))
    .with_html("comment_list", Html::raw(comment_html.join("\n")));
    let mut response = view.into_response();
    if !unrendered.is_empty() {
        // Tells a strangler router this page still needs WordPress to render fully.
        response = response.with_header("x-cms-unrendered", unrendered);
    }
    Ok(response)
}

fn seo(site: &Site, entry: &Entry, origin: &str) -> Head {
    let mut head = Head::new().title_template(format!("%s - {}", site.name));
    head = match &entry.seo_title {
        Some(title) if !title.is_empty() => head.exact_title(title),
        _ => head.title(&entry.title),
    };
    if let Some(description) = entry.seo_description.as_deref().filter(|d| !d.is_empty()) {
        head = head.description(description);
    }
    head = match entry.seo_canonical.as_deref().filter(|c| !c.is_empty()) {
        Some(url) => head.canonical_url(url),
        // An absolute URL, since the framework drops the trailing slash from a
        // relative one, and WordPress's URLs keep it.
        None => head.canonical_url(format!(
            "{origin}{}",
            site.url(entry.id, entry.path.as_deref().unwrap_or_default())
        )),
    };
    if entry.seo_noindex {
        head = head.hidden_from_robots();
    }
    head
}

#[derive(Serialize)]
struct PostSummary {
    title: String,
    url: String,
    date: Option<String>,
}

async fn posts(site: &Site) -> laravel::Result<Response> {
    let posts: Vec<PostSummary> = Entry::latest_posts(10)
        .await?
        .into_iter()
        .map(|post| PostSummary {
            url: site.url(post.id, post.path.as_deref().unwrap_or_default()),
            date: post.date(),
            title: post.title,
        })
        .collect();
    head::merge(Head::new().exact_title(&site.name).canonical());
    Ok(view("entries.index", data! { site, posts }).into_response())
}

fn not_found(site: &Site) -> laravel::Result<Response> {
    head::merge(
        Head::new()
            .title_template(format!("%s - {}", site.name))
            .title("Page not found"),
    );
    Ok(view("entries.not_found", data! { site })
        .with_status(404)
        .into_response())
}

async fn comments(entry_id: i64) -> laravel::Result<Vec<Comment>> {
    db::query!(
        "SELECT author_name, content, created_at FROM comments
         WHERE entry_id = {entry_id} AND status = 'approved' AND type = 'comment' ORDER BY created_at"
    )
    .select_as()
    .await
}

#[derive(db::FromRow)]
struct RedirectRule {
    source: String,
    target: String,
    status_code: i64,
    regex: bool,
}

/// The Redirection plugin's rules, matched as it matches them: plain sources
/// ignore case and a trailing slash, and regex sources match anywhere in the path.
async fn redirect(path: &str) -> laravel::Result<Option<Response>> {
    let enabled = true;
    let rules: Vec<RedirectRule> =
        db::query!("SELECT source, target, status_code, regex FROM redirects WHERE enabled = {enabled} ORDER BY id")
            .select_as()
            .await?;
    let normalized = path.trim_end_matches('/').to_lowercase();
    for rule in rules {
        let target = if rule.regex {
            let Ok(pattern) = Regex::new(&format!("(?i){}", rule.source)) else {
                continue;
            };
            let Some(found) = pattern.captures(path) else { continue };
            let mut target = String::new();
            found.expand(&rule.target, &mut target);
            target
        } else if rule.source.trim_end_matches('/').to_lowercase() == normalized {
            rule.target
        } else {
            continue;
        };
        let redirect = Redirect::to(target).status(rule.status_code as u16);
        return Ok(Some(redirect.into_response()));
    }
    Ok(None)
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
