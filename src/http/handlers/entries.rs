use laravel::db;
use laravel::http::{Request, Response};
use laravel::prelude::*;
use laravel::view::Html;
use regex::Regex;

use crate::content::pages::{self, Page};
use crate::content::{Entry, Site};

/// Stored pages change only through a refresh, which purges them from the edge, so
/// the edge may keep them for a day. Browsers revalidate every time.
const PAGE_CACHE: &str = "public, max-age=0, s-maxage=86400";

/// Redirection's rules can change without a purge, so redirects are kept briefly.
const REDIRECT_CACHE: &str = "public, max-age=0, s-maxage=300";

/// The front page: WordPress's static front page, or the latest posts.
pub async fn home() -> laravel::Result<Response> {
    if let Some(page) = Page::stored("/").await? {
        return Ok(respond(page));
    }
    Ok(respond(pages::home(&Site::load().await?).await?))
}

/// Any other URL: a redirect, an entry at that path, or a 404, in WordPress's order.
pub async fn show(request: Request) -> laravel::Result<Response> {
    let requested = request.path();
    if let Some(redirect) = redirect(requested).await? {
        return Ok(redirect);
    }
    // WordPress stores non-ASCII slugs with lowercase escapes, and browsers send
    // uppercase ones. Sending those to one URL keeps one copy at the edge, which
    // a publish purges.
    let lowercase = Regex::new("%[0-9A-Fa-f]{2}")
        .unwrap()
        .replace_all(requested, |escape: &regex::Captures| escape[0].to_lowercase());
    if lowercase != requested {
        return Ok(Redirect::to(lowercase.into_owned())
            .permanent()
            .into_response()
            .with_header("cache-control", REDIRECT_CACHE));
    }
    if let Some(page) = Page::stored(requested).await? {
        return Ok(respond(page));
    }

    let site = Site::load().await?;
    let path = requested.trim_matches('/');
    let Some(entry) = Entry::published_at_path(path).await? else {
        return Ok(respond(pages::not_found(&site).await?));
    };
    // WordPress answers each page on one URL and sends the others to it.
    let canonical = site.url(entry.id, path);
    if requested != canonical {
        return Ok(Redirect::to(canonical)
            .permanent()
            .into_response()
            .with_header("cache-control", REDIRECT_CACHE));
    }
    Ok(respond(pages::entry(&site, entry).await?))
}

/// An entry, private ones included, for someone holding a signed link to it.
/// The route checks the signature and its expiry. The page is rendered for each
/// request and never cached, so a link stops working the moment it expires.
pub async fn shared(Params(id): Params<i64>) -> laravel::Result<Response> {
    let site = Site::load().await?;
    let page = match Entry::shareable(id).await? {
        Some(mut entry) => {
            entry.seo_noindex = true;
            pages::entry(&site, entry).await?
        }
        None => pages::not_found(&site).await?,
    };
    Ok(Html::raw(page.html)
        .into_response()
        .with_status(page.status)
        .with_header("cache-control", "private, no-store")
        .with_header("x-robots-tag", "noindex, nofollow")
        // Links on the page mustn't hand the signed URL to other sites.
        .with_header("referrer-policy", "no-referrer"))
}

fn respond(page: Page) -> Response {
    let mut response = Html::raw(page.html)
        .into_response()
        .with_status(page.status)
        .with_header("cache-control", PAGE_CACHE);
    if let Some(unrendered) = page.unrendered {
        // Names what the page left out, for the parity check before cutover.
        response = response.with_header("x-cms-unrendered", unrendered);
    }
    response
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
        return Ok(Some(
            redirect.into_response().with_header("cache-control", REDIRECT_CACHE),
        ));
    }
    Ok(None)
}
