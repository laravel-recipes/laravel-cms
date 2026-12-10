# Laravel CMS

A content management system on Laravel for Rust, built to take over WordPress sites without a big-bang rewrite. Its schema keeps WordPress's IDs and stores block content unchanged, so a site can be imported again and again while WordPress stays live, and a report lists what still needs porting. "Laravel CMS" is a placeholder name.

So far it has the schema, the WordPress importer, and a public site that serves the imported content. There's no admin yet.

## Import a WordPress site

The importer reads the WordPress database directly and writes into the CMS's own database. Set both in `.env`:

```sh
DB_CONNECTION=mysql
DATABASE_URL=mysql://user:pass@127.0.0.1:3306/cms
WORDPRESS_DATABASE_URL=mysql://user:pass@127.0.0.1:3306/wordpress
```

Use `mariadb` as the driver and scheme when either database is MariaDB: the framework's MySQL upsert uses MySQL 8's `AS excluded` syntax, which MariaDB rejects.

```sh
cargo run -- migrate
cargo run -- wp:import            # --prefix wp_ for another table prefix
```

Each run upserts by WordPress ID, prints a summary, stores the full report in the `imports` table, and writes it to `storage/app/imports/<timestamp>.json`. Running it twice leaves the same rows. Entries, media, menu items and redirects that WordPress no longer has are deleted here too, so a page deleted in WordPress stops being served. The scheduler (`cargo run -- schedule:work`) runs the import every minute.

## What maps where

| WordPress | CMS |
| --- | --- |
| `wp_posts` (posts, pages, custom types) | `entries`, with `path` built from the slug and parent pages |
| revisions | `entry_revisions` |
| attachments, `_wp_attached_file`, `_wp_attachment_metadata` | `media` |
| `wp_terms` + `wp_term_taxonomy` (keyed by `term_taxonomy_id`) | `terms` |
| `wp_term_relationships` | `entry_terms` |
| `nav_menu` terms, `nav_menu_item` posts, `theme_mods_*` locations | `menus`, `menu_items` |
| `wp_users`, `wp_capabilities` | `users`, keeping the password hash and the granted role |
| `wp_comments` | `comments` |
| selected `wp_options` | `settings` (JSON values) |
| Yoast `_yoast_wpseo_*` meta | `entries.seo_*` |
| Redirection plugin's URL rules | `redirects` |
| any other post meta | `entries.fields` (JSON), listed in the report |

## The report

The report is the porting worklist: content types without a template, unknown taxonomies, meta keys kept in `fields`, blocks and shortcodes the CMS can't render yet with the entries that use them, and each active plugin marked as ported or not.

## The public site

`cargo run -- serve` serves imported entries on the URLs WordPress used, so links and search rankings carry over:

- `/` is WordPress's static front page, or the latest posts. A front page's own path, such as `/home/`, redirects to `/`.
- Every other path is an entry's `path`, with WordPress's trailing slash. A URL without the slash redirects to the one with it.
- Redirection plugin rules run first, matched as that plugin matches them: plain sources ignore case and a trailing slash, and regex sources match anywhere in the path.
- Drafts and unknown paths are 404s.
- Yoast's title, description, canonical URL and noindex flag go in the page's head. The main menu is the one in the theme's `primary` location.

Block content renders from its saved HTML, with the block comments removed. WordPress's `caption` and `gallery` shortcodes have renderers. A page using a shortcode or dynamic block without one still renders, without that piece, and its response names what's missing in an `X-Cms-Unrendered` header, such as `shortcode contact-form-7`. A strangler router can keep those pages on WordPress until a port exists.

Images load from the WordPress site's `wp-content/uploads`, so WordPress has to keep serving them until the files move.

## Pages are rendered when content changes

Public pages are rendered when content changes, not when someone visits. After each import, `wp:import` renders every public URL and stores the HTML in the `pages` table, and requests serve that stored HTML. `cargo run -- pages:render` does the same on demand; run it after a deploy that changes templates. A render only replaces the pages whose HTML changed and lists them.

That makes the public site cheap to cache at the edge:

- Public routes run outside the `web` middleware group, so their responses set no session or CSRF cookies. Laravel Cloud's edge cache never keeps a response that sets a cookie.
- Pages and 404s are sent with `Cache-Control: public, max-age=0, s-maxage=86400`, and redirects with `s-maxage=300`, since Redirection's rules can change without a render.
- With `CLOUD_API_TOKEN` and `CLOUD_ENVIRONMENT_ID` set, each render asks Laravel Cloud to purge the pages that changed or disappeared. It purges a page by prefix, because a purge by path leaves copies such as `/about/?utm_source=news` cached, and purges `/` by path so the home page doesn't clear the whole site. A purge Cloud refuses is retried on the next render, and more than 50 at once purge everything in one call.
- Visitors' cookies don't bypass Cloud's edge cache, so logged-in users see the same public pages as everyone else.

The site's public pages are plain server-rendered HTML, and the default templates use Inertia only in the admin. Laravel Cloud's edge cache ignores `Vary`, so an Inertia page's HTML and its JSON, which share one URL, would overwrite each other in the cache. If you want a more dynamic public UI, you can build it with Inertia, but those pages lose the edge cache.

## In front of a live WordPress site

While content moves over, the CMS is the site's front door and WordPress sits behind it, wherever it already runs. Set `WORDPRESS_URL` to where WordPress answers, such as `http://127.0.0.1:8000`, and keep WordPress's site URL (`home` and `siteurl`) set to the CMS's public address.

- The CMS answers plain page views (`GET` or `HEAD`, outside `/wp-*` and `.php` files) for the entries it can render fully. Query parameters such as `utm_source` don't change that; WordPress's own, such as `s` or `preview`, do.
- WordPress gets everything else as the visitor sent it: wp-admin, login, uploads, form posts, searches, feeds and archives, and any page the CMS answers with a 404, a server error or `X-Cms-Unrendered`. The proxy keeps the visitor's trailing slash and doesn't follow redirects. It sends WordPress its own host from `WORDPRESS_URL`, since hosts such as Laravel Cloud route by it, and the site's public host in `X-Site-Host`. The WordPress side must take that header as its host when it matches the site's URL, as [wordpress-go-strangler](https://github.com/laravel-recipes/wordpress-go-strangler) does, or WordPress builds links such as login redirects on its origin host.
- WordPress's responses, cookies included, pass back unchanged. `X-Served-By` says which side answered: `cms` or `wordpress`.

Editors keep working in wp-admin. The scheduler re-imports every minute, so their changes, deletions included, reach the CMS's pages within a minute. When every page renders in the CMS, unset `WORDPRESS_URL` and turn WordPress off.

## Deploy to Laravel Cloud

The demo runs at https://wordpress.laravel.recipes, with WordPress behind it at https://wp-origin.laravel.recipes. Cloud detects the app as Laravel for Rust and fills in its build and start commands.

| Setting | Value |
| --- | --- |
| Deploy command | `/var/www/bin/laravel-cms migrate --force && /var/www/bin/laravel-cms pages:render` |
| Database | its own database on any MySQL 8 or Postgres cluster |
| Scheduler | On (imports from WordPress every minute) |
| Variables | `APP_URL`, `WORDPRESS_URL`, `WORDPRESS_DATABASE_URL`, `CACHE_STORE=database`, `SESSION_DRIVER=database`, and for purging, `CLOUD_API_TOKEN` and `CLOUD_ENVIRONMENT_ID` |
| Custom domain | Required, with path blocking off, so `/wp-admin`, `/wp-login.php` and `/wp-content` reach the app and through it WordPress |

`WORDPRESS_DATABASE_URL` works best with a read-only database user. On Cloud's MySQL, use the cluster's private hostname (`….db.laravel.cloud`): the public hostname refused the read-only users created for this demo, and the private one accepted them. Environment variable changes take effect on the next deploy, including for one-off commands.

## License

MIT.
