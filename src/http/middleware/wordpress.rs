//! Puts the CMS in front of a live WordPress site while its content moves over.
//! The CMS answers the pages it has imported and can render fully; WordPress,
//! wherever it runs, answers everything else: its admin, login, files, forms,
//! searches, and pages the CMS flags with `X-Cms-Unrendered`.

use laravel::axum::body::{Body, to_bytes};
use laravel::axum::extract::OriginalUri;
use laravel::axum::http;
use laravel::config::Section;
use laravel::http::client::{Client, reqwest};
use laravel::http::{Next, Request, Response, middleware};
use laravel::prelude::*;

use crate::config::services::WordPress;

/// The header the CMS sets on a page with a shortcode or block it can't render yet.
pub const UNRENDERED: &str = "x-cms-unrendered";

/// Query parameters that mean something to WordPress but not to the CMS, such as
/// a search or a preview. Others, such as `utm_source`, don't change the page.
const WORDPRESS_QUERY: &[&str] = &[
    "s",
    "p",
    "page_id",
    "preview",
    "preview_id",
    "attachment_id",
    "cat",
    "tag",
    "author",
    "feed",
    "m",
    "paged",
    "replytocom",
    "rest_route",
    "post_type",
    "name",
    "pagename",
    "year",
    "monthnum",
    "day",
];

/// Headers that describe one connection, not the request, so they aren't passed on.
const HOP_BY_HOP: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-connection",
    "transfer-encoding",
    "te",
    "trailer",
    "upgrade",
];

/// The client for WordPress. It doesn't follow redirects: the visitor does.
pub struct WordPressClient(Client);

impl WordPressClient {
    pub fn new() -> Self {
        Self(Client::new().configure_transport(|transport| transport.redirect(reqwest::redirect::Policy::none())))
    }
}

impl Default for WordPressClient {
    fn default() -> Self {
        Self::new()
    }
}

#[middleware]
pub async fn behind_wordpress(
    wordpress: Section<WordPress>,
    client: Inject<WordPressClient>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let Some(base) = wordpress
        .url
        .as_deref()
        .filter(|url| !url.is_empty())
        .map(|url| url.trim_end_matches('/').to_owned())
    else {
        return Ok(next.run(request).await);
    };
    let request = request.into_http();
    if !for_the_cms(&request) {
        return proxy(&client.0, &base, request).await;
    }

    // A page view has no body, so WordPress can get the same request again.
    let (parts, _) = request.into_parts();
    let replay = http::Request::from_parts(parts.clone(), Body::empty());
    let response = next
        .run(Request::from_http(http::Request::from_parts(parts, Body::empty())))
        .await;
    let status = response.status().as_u16();
    if status == 404 || status >= 500 || response.headers().contains_key(UNRENDERED) {
        return proxy(&client.0, &base, replay).await;
    }
    Ok(response.with_header("x-served-by", "cms"))
}

/// Whether the CMS may answer: a plain page view outside WordPress's own paths.
fn for_the_cms<B>(request: &http::Request<B>) -> bool {
    let uri = sent(request.uri(), request.extensions());
    let path = uri.path();
    let wordpress_query = uri.query().is_some_and(|query| {
        query
            .split('&')
            .any(|pair| WORDPRESS_QUERY.contains(&pair.split('=').next().unwrap_or_default()))
    });
    matches!(*request.method(), http::Method::GET | http::Method::HEAD)
        && !wordpress_query
        && !path.starts_with("/wp-")
        && !path.ends_with(".php")
        && path != "/xmlrpc.php"
}

/// The URI the visitor sent. Routing trims a trailing slash, which every
/// WordPress permalink has, so WordPress would redirect to the same URL forever.
fn sent<'a>(uri: &'a http::Uri, extensions: &'a http::Extensions) -> &'a http::Uri {
    extensions.get::<OriginalUri>().map_or(uri, |original| &original.0)
}

/// Sends the request to WordPress as the visitor sent it and returns its answer as
/// it is. WordPress gets its own host in `Host`, which hosts such as Laravel
/// Cloud route by, and the visitor's in `X-Site-Host`, which WordPress has
/// to take as its host or it redirects to itself.
async fn proxy(client: &Client, base: &str, request: http::Request<Body>) -> laravel::Result<Response> {
    let (parts, body) = request.into_parts();
    let body = to_bytes(body, 64 << 20)
        .await
        .map_err(|e| laravel::abort_with(413, e.to_string()))?;
    let path = sent(&parts.uri, &parts.extensions)
        .path_and_query()
        .map_or("/", |p| p.as_str());

    let mut forwarded = client.request(parts.method.clone(), format!("{base}{path}"));
    for (name, value) in &parts.headers {
        let Ok(value) = value.to_str() else { continue };
        if !HOP_BY_HOP.contains(&name.as_str()) && !["host", "content-type", "content-length"].contains(&name.as_str())
        {
            forwarded = forwarded.header(name.as_str(), value);
        }
    }
    let host = parts
        .headers
        .get("host")
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    let scheme = parts
        .headers
        .get("x-forwarded-proto")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("http");
    // Hosts such as Laravel Cloud overwrite X-Forwarded-Host with the host they
    // were asked for, so the site's host also goes in a header of its own.
    forwarded = forwarded
        .header("x-forwarded-host", host)
        .header("x-site-host", host)
        .header("x-forwarded-proto", scheme);
    if !body.is_empty() {
        let content_type = parts
            .headers
            .get("content-type")
            .and_then(|h| h.to_str().ok())
            .unwrap_or_default();
        forwarded = forwarded.body(body, content_type);
    }

    let answer = forwarded
        .send()
        .await
        .map_err(|e| laravel::abort_with(502, format!("WordPress: {e}")))?;
    let mut response = http::Response::builder().status(answer.status());
    for (name, value) in answer.headers() {
        if !HOP_BY_HOP.contains(&name.as_str()) {
            response = response.header(name, value);
        }
    }
    let response = response
        .body(Body::from(answer.bytes().clone()))
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(Response::new(response).with_header("x-served-by", "wordpress"))
}
