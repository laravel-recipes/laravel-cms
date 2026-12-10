use laravel::db::AnyTransaction;

// Public pages rendered when content changes, so requests never render them and the
// edge cache can keep them until they change again.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("pages", |table| {
            // The URL path the page answers on, such as `/` or `/about/team/`.
            table.string("path").length(500).primary();
            table.integer("status").default(200);
            table.long_text("html");
            // Blocks and shortcodes the page couldn't render, for `x-cms-unrendered`.
            table.text("unrendered").nullable();
            table.string("hash").length(64);
            table.timestamp("rendered_at");
        })
        .await?;

    // Paths whose edge-cached copies are stale. A failed purge stays here and is
    // retried on the next render.
    tx.schema()
        .create("page_purges", |table| {
            table.string("path").length(500).primary();
        })
        .await
}
