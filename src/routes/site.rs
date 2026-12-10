use laravel::prelude::*;

use crate::http::handlers::entries;

/// The public site. These routes run outside the `web` group, so their responses set
/// no session or CSRF cookies and the edge cache can keep them.
pub fn routes(route: &mut Router) {
    route.get("/", entries::home);

    // Every other URL belongs to the site's content, so entries answer them.
    route.fallback(entries::show);
}
