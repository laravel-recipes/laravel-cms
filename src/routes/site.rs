use laravel::http::middleware::ValidateSignature;
use laravel::prelude::*;

use crate::http::handlers::{comments, entries, media};

/// The public site. These routes run outside the `web` group, so their responses set
/// no session or CSRF cookies and the edge cache can keep them.
pub fn routes(route: &mut Router) {
    route.get("/", entries::home);
    // A signed link to an entry, such as a private one. WordPress slugs can't be
    // `-`, so no imported URL starts with `/-/`.
    route
        .get("/-/shared/{entry}", entries::shared)
        .middleware(ValidateSignature);

    // The comment form on cached pages posts here. Forms on pages from before the
    // switch from WordPress post to WordPress's own address.
    route.post("/-/comments", comments::store);
    route.post("/wp-comments-post.php", comments::store);

    // Links to WordPress's uploads, such as images in saved content.
    route.get("/wp-content/uploads/{*file}", media::uploaded);

    // Every other URL belongs to the site's content, so entries answer them.
    route.fallback(entries::show);
}
