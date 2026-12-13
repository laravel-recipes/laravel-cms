# Laravel CMS

A content management system on Laravel for Rust, built to take over WordPress sites without a big-bang rewrite. Its schema keeps WordPress's IDs and stores block content unchanged, so a site can be imported again and again while WordPress stays live, and a report lists what still needs porting. "Laravel CMS" is a placeholder name.

So far it has the schema, the WordPress importer, a public site that serves the imported content, and admin login for imported users. The rest of the admin comes next.

## Import a WordPress site

The importer reads a WordPress site over its REST API, signed in as an administrator with an [Application Password](https://make.wordpress.org/core/2020/11/05/application-passwords-integration-guide/) (Users → Profile → Application Passwords), so it needs no access to the site's server or database. Set the site and the CMS's own database in `.env`:

```sh
DATABASE_URL=postgres://postgres@127.0.0.1/laravel
WORDPRESS_URL=https://example.com
WORDPRESS_USERNAME=admin
WORDPRESS_APP_PASSWORD="abcd efgh ijkl mnop qrst uvwx"
```

```sh
cargo run -- migrate
cargo run -- wp:import
```

The API answers on `/wp-json/` on sites with pretty permalinks; on sites with plain permalinks (`?p=123`), the import finds it on `?rest_route=` instead. Security plugins such as Wordfence turn Application Passwords off by default; the import stops and says so until an administrator turns them back on.

The REST API hides some things the CMS needs. Install the companion plugin in [`wordpress-plugin/laravel-cms-export`](wordpress-plugin/laravel-cms-export) to get them: users' password hashes, so people keep their passwords; every post's meta, including SEO plugins' titles and descriptions; term IDs as WordPress links them; and a few settings. It only reads, and only answers administrators. Without it the import still runs, keeps any hashes the CMS already has, imports only the meta and ACF fields the REST API shows, and says what it left out in the report. Post types the REST API doesn't show, such as Contact Form 7's forms, aren't imported either way; with the plugin, the report lists them.

### Or read the database

When you can reach WordPress's database, the importer can read it instead, which needs no plugin. Leave the `WORDPRESS_URL` settings empty and set:

```sh
WORDPRESS_DATABASE_URL=mysql://user:pass@127.0.0.1:3306/wordpress
```

Use `mariadb` as the driver and scheme when either database is MariaDB: the framework's MySQL upsert uses MySQL 8's `AS excluded` syntax, which MariaDB rejects. Pass `--prefix` to `wp:import` when the tables don't start with `wp_`.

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
| `wp_users`, `wp_capabilities` | `users`, with the email lowercased, the WordPress hash in `legacy_password`, and the granted role |
| `wp_comments` | `comments` |
| selected `wp_options` | `settings` (JSON values) |
| Yoast `_yoast_wpseo_*` meta | `entries.seo_*`, as templates |
| Yoast's separator and post and page templates (`wpseo_titles`) | `settings` (`seo_*`) |
| Redirection plugin's URL rules | `redirects` |
| any other post meta | `entries.fields` (JSON), listed in the report |

A page's `path` is its parents' slugs and its own. A post's is its permalink, built as WordPress's `get_permalink` builds it from the permalink structure: every core tag (`%year%`, `%monthnum%`, `%day%`, `%hour%`, `%minute%`, `%second%`, `%postname%`, `%post_id%`, `%category%`, `%author%`) works, with dates in the site's time zone and the category with the lowest ID. Over REST, each post's own permalink template is used, which includes what plugins change, such as a primary category. Under plain permalinks, posts' paths are `?p=123` and pages' are `?page_id=45`, as WordPress's are. Posts get no path under a tag a plugin adds, and the report says how many.

Every site answers `?p=` and `?page_id=`, as WordPress does. Under plain permalinks they're the entries' own URLs, served whatever else the query carries. Otherwise, or when `?p=` names a page, they redirect to the entry's URL and keep the rest of the query. The static front page's ID redirects to `/`, where WordPress serves it at both, so the edge keeps one copy.

## The report

The report is the porting worklist: content types without a template, unknown taxonomies, meta keys kept in `fields`, blocks and shortcodes the CMS can't render yet with the entries that use them, and each active plugin marked as ported or not.

The CMS has no post passwords. A published post WordPress protects with a password is imported as private, so it gets no public page, and the report lists it. Its readers need accounts, or a signed link to the post:

```sh
cargo run -- entries:share 42 --days 30
```

Anyone with the link can read the entry until it expires (7 days by default), without an account. Shared pages are rendered for each request and never cached, so a link stops working the moment it expires, and they tell search engines not to index them. A link can't be revoked before it expires, except by rotating `APP_KEY`, which ends every link at once.

## The public site

`cargo run -- serve` serves imported entries on the URLs WordPress used, so links and search rankings carry over:

- `/` is WordPress's static front page, or the latest posts. A front page's own path, such as `/home/`, redirects to `/`.
- Every other path is an entry's `path`, with WordPress's trailing slash. A URL without the slash redirects to the one with it.
- Non-ASCII slugs are stored percent-encoded with lowercase escapes, as WordPress stores them. A URL with uppercase escapes, as browsers send, redirects to the lowercase one, so the edge keeps one copy, which a publish purges. WordPress serves both instead.
- Redirection plugin rules run first, matched as that plugin matches them: plain sources ignore case and a trailing slash, and regex sources match anywhere in the path.
- Drafts and unknown paths are 404s.
- Yoast's title, description, canonical URL and noindex flag go in the page's head. Titles and descriptions stay Yoast templates, filled in when the page renders: `%%sep%%`, `%%title%%`, `%%sitename%%`, `%%sitedesc%%` and `%%date%%`, with the site's separator. Other variables are left out, as Yoast leaves out ones it can't fill. An entry with no title of its own uses the site's template for its type. Over REST, Yoast's settings come from the companion plugin. The main menu is the one in the theme's `primary` location.

WordPress's `caption` and `gallery` shortcodes have renderers. A page using a shortcode, or a dynamic block with no component (see below), still renders, without that piece, and its response names what's missing in an `X-Cms-Unrendered` header, such as `shortcode contact-form-7`. Pages like that need a port before cutover.

Images load from the WordPress site's `wp-content/uploads`, so WordPress has to keep serving them until the files move.

## Pages are React, rendered to HTML when content changes

The public site is React, in `resources/js/site`: starter layouts for a page, a post, a list of posts (the latest posts and category, tag and date archives), search results and the 404 page, and a component for each block type that needs one. They're the app's own files, like a Laravel starter kit's, so change them freely. `render.tsx` picks an entry's layout by its WordPress page template, then its type, so a page template or custom post type can get a layout of its own. `npm run build` bundles it into `bootstrap/site/render.js`, and the CMS runs that script with Node once per render pass, sending it every page at once. No Node server runs between renders, and visitors get plain HTML with no JavaScript.

Blocks render the way WordPress renders them. `resources/js/site/blocks/parse.ts` reads WordPress's block format into the same tree as WordPress's `parse_blocks`, checked against all of Gutenberg's parser fixtures (`npm test` downloads them; they're GPL, so they aren't committed). Most blocks render as the HTML WordPress saved. Components in `blocks/core.ts` add what WordPress 7.2 adds when it renders: `wp-block-paragraph` on paragraphs, and the block class on older headings and lists. `blocks/layout.ts` ports WordPress's layout support: flow, constrained, flex and grid layouts get WordPress's classes, and the CSS each block's layout needs goes in its page's head. WordPress names that CSS's class with a hash that includes the theme's gap setting; with no theme, the CMS's names match a WordPress site whose theme sets no gap.

`blocks/dynamic.ts` renders core's dynamic blocks from the site's content, which the CMS sends with each refresh: site title and tagline, post title and date, latest posts, latest comments (without Gravatar avatars), page list, categories, tag cloud, archives, and navigation with its links, submenus and home link. Navigation renders as a plain list, as WordPress renders it with its overlay menu turned off, and submenus open on hover and focus with CSS, so pages need no script. Block-editor menus (`wp_navigation`) are imported for it.

On Gutenberg's fixtures, rendered without site content, 289 of 388 render the same as WordPress's `do_blocks`, ignoring whitespace, and 11 more differ only in the theme-dependent class names above. Most of the rest depend on the theme (global padding, fluid font sizes), on WordPress's interactivity attributes, or on the site's content; 17 use dynamic blocks with no component yet, such as the comment template blocks.

The Comments block's parts (title, comment template, author name, date and content, comment count and link) render the entry's approved comments as WordPress 7.2 does, threaded to the site's depth and in its order. Avatars, reply and edit links and comment pagination render nothing on static pages, and the comment form is named as unrendered until the CMS accepts comments.

Search uses Laravel's search (`SEARCH_ENGINE`), which defaults to the `database` engine and a full-text index on entries' title, excerpt and content. Set `SEARCH_ENGINE` to `meilisearch`, `typesense` or `turbopuffer` to move it to that service; each import syncs the index, and `laravel-cms search:import Entry` fills it the first time. It answers WordPress's `?s=`, `/search/term/` and `/page/2/?s=` URLs, renders on each request, and the edge keeps each results page for five minutes. On MySQL the database engine finds entries with any of the words, ranked by relevance; on PostgreSQL, entries with all of them.

Query Loops pick posts from the site's content as WordPress's query block does, and each other page of a paginated loop, such as `/news/?query-1-page=2`, is rendered at publish time and stored as its own page, so pagination is plain links the edge can cache. A page past a loop's last is not found, where WordPress shows its no-results message. Register a component for any block with `register` from `blocks/render.ts`.

Public pages are rendered when content changes, not when someone visits. After each import, `wp:import` renders every public URL and stores the HTML in the `pages` table, and requests serve that stored HTML. `cargo run -- pages:render` does the same on demand; run it after a deploy that changes the React components. A render only replaces the pages whose HTML changed and lists them.

That makes the public site cheap to cache at the edge:

- Public routes run outside the `web` middleware group, so their responses set no session or CSRF cookies. Laravel Cloud's edge cache never keeps a response that sets a cookie.
- Pages and 404s are sent with `Cache-Control: public, max-age=0, s-maxage=86400`, and redirects with `s-maxage=300`, since Redirection's rules can change without a render.
- With `CLOUD_API_TOKEN` and `CLOUD_ENVIRONMENT_ID` set, each render asks Laravel Cloud to purge the pages that changed or disappeared. It purges a page by prefix, because a purge by path leaves copies such as `/about/?utm_source=news` cached, and purges `/` by path so the home page doesn't clear the whole site. A purge Cloud refuses is retried on the next render, and more than 50 at once purge everything in one call.
- Visitors' cookies don't bypass Cloud's edge cache, so logged-in users see the same public pages as everyone else.

The site's public pages are React rendered to plain HTML, and the default templates use Inertia only in the admin. Laravel Cloud's edge cache ignores `Vary`, so an Inertia page's HTML and its JSON, which share one URL, would overwrite each other in the cache. If you want a more dynamic public UI, you can build it with Inertia, but those pages lose the edge cache.

## Logging in

Users log in at `/admin/login` with their email and the password they had in WordPress. The first login checks the password against the hash WordPress stored, the way WordPress does: its 6.8+ `$wp$` hashes, older phpass `$P$` hashes, plain bcrypt and pre-2.5 MD5 hashes. If it matches, the CMS saves a standard Laravel bcrypt hash in `password`, clears `legacy_password`, and from then on Laravel's own login checks the password. Imports never write to `password`, so a user who has logged in here keeps their password even though each import refreshes `legacy_password`; the WordPress hash only counts while `password` is empty. Anyone can set a new password by email from "Forgot your password?" on the login page, which is how users whose hash the import couldn't read get in. A reset also clears `legacy_password`. Reset links last an hour and work once.

Mail is standard Laravel mail, and it logs instead of sending until you set `MAIL_MAILER`. On Laravel Cloud, Resend is the simplest: connect it to the environment and set `MAIL_MAILER=resend` and a `MAIL_FROM_ADDRESS` on a domain Resend has verified. Reset emails are queued, so run a queue worker, or set `QUEUE_CONNECTION=sync` to send them during the request.

The admin runs in the `web` group with sessions and Inertia, so the edge cache passes it through. The public site stays outside that group.

## Moving off WordPress

Editors keep working in WordPress until cutover. The scheduler re-imports every minute, so their changes, deletions included, reach the CMS's pages within a minute. Point the site's domain at the CMS when every page renders, then turn WordPress off.

## Deploy to Laravel Cloud

The demo runs at https://wordpress.laravel.recipes. Its WordPress, where editors still work, runs separately at https://wp-origin.laravel.recipes, and its images load from there. Cloud detects the app as Laravel for Rust and fills in its build and start commands.

| Setting | Value |
| --- | --- |
| Deploy command | `/var/www/bin/laravel-cms migrate --force && /var/www/bin/laravel-cms pages:render` |
| Database | its own database on any MySQL 8 or Postgres cluster |
| Scheduler | On (imports from WordPress every minute) |
| Email | Resend, attached to the environment, which sets `MAIL_MAILER`, `RESEND_API_KEY` and the sender. The demo sends from `noreply@artisan.build` |
| Variables | `APP_URL`, `WORDPRESS_DATABASE_URL` (or the three `WORDPRESS_URL` settings), `CACHE_STORE=database`, `SESSION_DRIVER=database`, `QUEUE_CONNECTION=sync` so reset emails send without a worker, and for purging, `CLOUD_API_TOKEN` and `CLOUD_ENVIRONMENT_ID` |

`WORDPRESS_DATABASE_URL` works best with a read-only database user. On Cloud's MySQL, use the cluster's private hostname (`….db.laravel.cloud`): the public hostname refused the read-only users created for this demo, and the private one accepted them. Environment variable changes take effect on the next deploy, including for one-off commands.

## License

MIT.
