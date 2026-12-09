# Laravel CMS

A content management system on Laravel for Rust, built to take over WordPress sites without a big-bang rewrite. Its schema keeps WordPress's IDs and stores block content unchanged, so a site can be imported again and again while WordPress stays live, and a report lists what still needs porting. "Laravel CMS" is a placeholder name.

This first slice has the schema and the WordPress importer. There's no admin or front end yet.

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

Each run upserts by WordPress ID, prints a summary, stores the full report in the `imports` table, and writes it to `storage/app/imports/<timestamp>.json`. Running it twice leaves the same rows. Rows deleted in WordPress aren't deleted here.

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

## License

MIT.
