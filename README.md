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

## Behind the WordPress strangler

[wordpress-go-strangler](https://github.com/laravel-recipes/wordpress-go-strangler) puts this CMS in front of the live WordPress site when its `CMS_URL` points here. The Go app asks the CMS for each plain page view and serves WordPress instead when the CMS answers 404 or 5xx, sets `X-Cms-Unrendered`, or doesn't answer. Outside Laravel Cloud the CMS trusts forwarded headers from loopback, so its canonical links use the visitor's scheme and host.

## License

MIT.
