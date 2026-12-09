use laravel::db::AnyTransaction;

// Content keeps WordPress's IDs, slugs, dates and block markup, so an import is a
// copy and links between records survive it. See the "Laravel CMS design" doc.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("entries", |table| {
            table.id();
            table.string("type").length(40).index();
            table.string("status").length(20).index();
            table.string("slug").length(200).index();
            // The URL path the entry answers on, without slashes, such as `about`
            // or `services/boilers`. NULL until the entry is public.
            table.string("path").length(500).nullable().index();
            table.text("title");
            table.long_text("content");
            table.text("excerpt");
            table.big_integer("author_id").unsigned().nullable().index();
            table.big_integer("parent_id").unsigned().nullable().index();
            table.integer("menu_order").default(0);
            table.string("template").nullable();
            table.big_integer("featured_media_id").unsigned().nullable();
            table.string("seo_title").length(500).nullable();
            table.text("seo_description").nullable();
            table.string("seo_canonical").length(500).nullable();
            table.boolean("seo_noindex").default(false);
            // Custom fields the CMS has no column for yet, by meta key.
            table.json("fields");
            table.timestamp("published_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("entry_revisions", |table| {
            table.id();
            table.big_integer("entry_id").unsigned().index();
            table.big_integer("author_id").unsigned().nullable();
            table.text("title");
            table.long_text("content");
            table.text("excerpt");
            table.timestamp("created_at").nullable();
        })
        .await?;

    tx.schema()
        .create("media", |table| {
            table.id();
            table.string("slug").length(200);
            table.text("title");
            // Relative to the uploads directory, such as `2026/12/boiler.jpg`.
            table.string("file").length(500);
            table.string("mime_type").length(100);
            table.text("alt");
            table.text("caption");
            table.text("description");
            table.integer("width").nullable();
            table.integer("height").nullable();
            table.big_integer("author_id").unsigned().nullable();
            table.big_integer("entry_id").unsigned().nullable().index();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("terms", |table| {
            // WordPress's term_taxonomy_id, which relationships point at.
            table.id();
            table.string("taxonomy").length(40);
            table.string("name");
            table.string("slug").length(200);
            table.text("description");
            table.big_integer("parent_id").unsigned().nullable();
            table.unique(["taxonomy", "slug"]);
        })
        .await?;

    tx.schema()
        .create("entry_terms", |table| {
            table.big_integer("entry_id").unsigned();
            table.big_integer("term_id").unsigned().index();
            table.integer("position").default(0);
            table.primary(["entry_id", "term_id"]);
        })
        .await?;

    tx.schema()
        .create("menus", |table| {
            table.id();
            table.string("name");
            table.string("slug").length(200).unique();
            table.string("location").nullable();
        })
        .await?;

    tx.schema()
        .create("menu_items", |table| {
            table.id();
            table.big_integer("menu_id").unsigned().index();
            table.big_integer("parent_id").unsigned().nullable();
            table.integer("position").default(0);
            table.string("title").default("");
            // `entry`, `term` or `custom`.
            table.string("kind").length(20);
            table.big_integer("target_id").unsigned().nullable();
            table.string("url").length(2000).nullable();
        })
        .await?;

    tx.schema()
        .create("comments", |table| {
            table.id();
            table.big_integer("entry_id").unsigned().index();
            table.big_integer("parent_id").unsigned().nullable();
            table.big_integer("user_id").unsigned().nullable();
            table.string("author_name");
            table.string("author_email").length(100);
            table.string("author_url").length(200);
            table.text("content");
            // `approved`, `pending`, `spam` or `trash`.
            table.string("status").length(20).index();
            table.string("type").length(20).default("comment");
            table.timestamp("created_at").nullable();
        })
        .await?;

    tx.schema()
        .create("settings", |table| {
            table.string("key").primary();
            table.json("value");
        })
        .await?;

    tx.schema()
        .create("redirects", |table| {
            table.id();
            table.string("source").length(2000);
            table.string("target").length(2000);
            table.integer("status_code").default(301);
            table.boolean("regex").default(false);
            table.boolean("enabled").default(true);
        })
        .await?;

    tx.schema()
        .create("imports", |table| {
            table.id();
            table.string("source");
            table.json("report");
            table.timestamp("started_at");
            table.timestamp("finished_at");
        })
        .await
}
