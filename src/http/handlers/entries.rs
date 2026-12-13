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

/// Search results change without a purge, so the edge keeps them briefly.
const SEARCH_CACHE: &str = "public, max-age=0, s-maxage=300";

/// Redirection's rules can change without a purge, so redirects are kept briefly.
const REDIRECT_CACHE: &str = "public, max-age=0, s-maxage=300";

/// The front page: WordPress's static front page, or the latest posts. It also
/// answers WordPress's `?p=123` and `?page_id=45` URLs.
pub async fn home(request: Request) -> laravel::Result<Response> {
    let query = request.uri().query().unwrap_or_default();
    if let Some(terms) = param(query, "s") {
        let page = param(query, "paged").and_then(|p| p.parse().ok()).unwrap_or(1);
        return search(&terms, page).await;
    }
    if let Some(response) = by_id(query).await? {
        return Ok(response);
    }
    if let Some(response) = loop_page("/", query).await? {
        return Ok(response);
    }
    if let Some(page) = Page::stored("/").await? {
        return Ok(respond(page));
    }
    Ok(respond(pages::home(&Site::load().await?).await?))
}

/// An entry asked for by ID, as every WordPress site answers it. Under plain
/// permalinks that's the entry's own URL, so it's served, whatever else the query
/// carries, such as `utm_source`. Otherwise, as when `?p=` names a page, it
/// redirects to the entry's URL and keeps the rest of the query, as WordPress does.
async fn by_id(query: &str) -> laravel::Result<Option<Response>> {
    let mut asked = None;
    let mut rest = Vec::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        match pair.split_once('=') {
            Some((key @ ("p" | "page_id"), value)) if asked.is_none() && value.parse::<i64>().is_ok() => {
                asked = Some((key, value.parse::<i64>().unwrap_or_default()));
            }
            _ => rest.push(pair),
        }
    }
    let Some((key, id)) = asked else {
        return Ok(None);
    };

    let site = Site::load().await?;
    let entry = Entry::published(id).await?.filter(|entry| entry.path.is_some());
    let Some(entry) = entry else {
        return Ok(Some(respond(pages::not_found(&site).await?)));
    };
    let url = site.url(entry.id, entry.path.as_deref().unwrap_or_default());
    if url == format!("/?{key}={id}") {
        if let Some(response) = loop_page(&url, query).await? {
            return Ok(Some(response));
        }
        let page = match Page::stored(&url).await? {
            Some(page) => page,
            None => pages::entry(&site, entry).await?,
        };
        return Ok(Some(respond(page)));
    }
    let target = match rest.is_empty() {
        true => url,
        false => format!("{url}{}{}", if url.contains('?') { '&' } else { '?' }, rest.join("&")),
    };
    Ok(Some(
        Redirect::to(target)
            .permanent()
            .into_response()
            .with_header("cache-control", REDIRECT_CACHE),
    ))
}

/// Any other URL: a redirect, an entry at that path, or a 404, in WordPress's order.
pub async fn show(request: Request) -> laravel::Result<Response> {
    let requested = request.path();
    if let Some(redirect) = redirect(requested).await? {
        return Ok(redirect);
    }
    // WordPress's search URLs: `/search/term/` and `/page/2/?s=term`, each with later pages.
    let query = request.uri().query().unwrap_or_default();
    let searched = Regex::new(r"^/search/([^/]+)(?:/page/(\d+))?/?$").unwrap();
    if let Some(found) = searched.captures(requested) {
        let terms = param(&format!("s={}", &found[1]), "s").unwrap_or_default();
        let page = found.get(2).and_then(|p| p.as_str().parse().ok()).unwrap_or(1);
        return search(&terms, page).await;
    }
    let paged = Regex::new(r"^/page/(\d+)/?$").unwrap();
    if let (Some(found), Some(terms)) = (paged.captures(requested), param(query, "s")) {
        return search(&terms, found[1].parse().unwrap_or(1)).await;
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
    if let Some(response) = loop_page(requested, request.uri().query().unwrap_or_default()).await? {
        return Ok(response);
    }
    if let Some(page) = Page::stored(requested).await? {
        return Ok(respond(page));
    }
    // A list's first page has no `page/1` of its own. WordPress serves it there
    // too; one URL keeps one copy at the edge.
    if let Some(first) = Regex::new("^(.*?)/page/1(/?)$").unwrap().captures(requested) {
        let target = match format!("{}{}", &first[1], &first[2]) {
            path if path.is_empty() => "/".to_owned(),
            path => path,
        };
        if Page::stored(&target).await?.is_some() {
            return Ok(Redirect::to(target)
                .permanent()
                .into_response()
                .with_header("cache-control", REDIRECT_CACHE));
        }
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

/// A page of a Query Loop past its first, such as `/news/?query-1-page=2`, which
/// is stored as its own page. Pages past the last one aren't found. Any other
/// parameters, such as `utm_source`, are ignored, as for every stored page.
async fn loop_page(url: &str, query: &str) -> laravel::Result<Option<Response>> {
    let pattern = Regex::new(r"^query(?:-\d+)?-page$").unwrap();
    let asked = query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        let page = value.parse::<u32>().ok()?;
        pattern.is_match(key).then_some((key, page))
    });
    let Some((key, page)) = asked.filter(|(_, page)| *page > 1) else {
        return Ok(None);
    };
    let separator = if url.contains('?') { '&' } else { '?' };
    if let Some(page) = Page::stored(&format!("{url}{separator}{key}={page}")).await? {
        return Ok(Some(respond(page)));
    }
    // A page past a loop's last is not found. A page without that loop, or whose
    // loop has one page, answers as it would without the parameter.
    if Page::stored(&format!("{url}{separator}{key}=2")).await?.is_none() {
        return Ok(None);
    }
    Ok(Some(respond(pages::not_found(&Site::load().await?).await?)))
}

/// The first value of `key` in a query string, decoded.
fn param(query: &str, key: &str) -> Option<String> {
    form_urlencoded::parse(query.as_bytes())
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

/// A page of search results. They render on each request, since the terms are
/// the visitor's, and the edge keeps each for a few minutes.
async fn search(terms: &str, page: u64) -> laravel::Result<Response> {
    let site = Site::load().await?;
    let page = match pages::search(&site, terms.trim(), page.max(1)).await? {
        Some(page) => page,
        None => return Ok(respond(pages::not_found(&site).await?)),
    };
    Ok(Html::raw(page.html)
        .into_response()
        .with_status(page.status)
        .with_header("cache-control", SEARCH_CACHE))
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
