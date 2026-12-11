# WordPress test sites

Six WordPress sites with synthetic content, used to try the migration on ourselves before a real customer's site. They run on the `wordpress-demos` Forge server (Artisan Build organisation) at `<name>.on-forge.com`, which gives each site HTTPS so Application Passwords work.

| Site | Models | Tests |
| --- | --- | --- |
| `harbour-notes` | Personal blog | Core only, block theme, navigation block, comments, galleries |
| `riverside-pantry` | Small non-profit | **Wordfence blocking Application Passwords**, Classic Editor, Yoast, Contact Form 7, GiveWP |
| `northfield-arts` | Non-profit on a page builder | Elementor pages, The Events Calendar, WPForms Lite, Rank Math, Redirection |
| `the-meridian-review` | Mid-size publisher | 1,500 posts, dated permalinks, every post status, 3,000 comments, old slugs, Co-Authors Plus, 200 conditional and regex redirects |
| `hollis-grant` | Business site on custom fields | Custom post types and taxonomies, repeaters, flexible content and relationships (some hidden from REST), AIOSEO, a custom role |
| `kitchen-sink-co` | Agency site with many plugins | WooCommerce products and orders, Elementor, four form plugins, TablePress, ACF, Wordfence with Application Passwords on |

Every site has the companion plugin, drops all outgoing mail, and asks search engines not to index it. Each has users with a WordPress 7 password hash and users with an old phpass hash, sharing one test password.

## Credentials

Amp personal secrets hold everything: `WP_TESTBED_<SITE>_ADMIN_PASSWORD` (admin user `<site>-admin`), `WP_TESTBED_<SITE>_APP_PASSWORD` (that admin's Application Password), and `WP_TESTBED_USER_PASSWORD` (the synthetic users). `<SITE>` is `HARBOUR`, `RIVERSIDE`, `NORTHFIELD`, `MERIDIAN`, `HOLLIS` or `KITCHEN`.

## Rebuilding a site

The generators in `gen/` write a spec of users, media, terms, posts, forms, events, products, menus and redirects. `server/rebuild.sh` empties the site (keeping its first admin) and loads the spec with WP-CLI, so a site can be reset after an import test changes it.

```sh
cd testbed/wordpress/gen && python3 build.py harbour /tmp/harbour.json && cd ..
scp server/* /tmp/harbour.json forge@<server>:testbed/
ssh forge@<server> 'testbed/rebuild.sh harbour-notes.on-forge.com testbed/harbour.json' < user-password-file
```

The generators are seeded, so each rebuild produces the same content. A new server needs `server/sites.sh` first, which installs themes, plugins, the companion plugin and the photos. `forge.sh` calls the Forge API with `$FORGE_TESTBED_TOKEN`.
