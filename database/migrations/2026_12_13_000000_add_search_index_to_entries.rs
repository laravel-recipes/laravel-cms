use laravel::db::AnyTransaction;

// The public site's search matches entries' words through this index, as
// `models::Entry` marks them.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("entries", |table| {
            table.full_text(["title", "excerpt", "content"]);
        })
        .await
}
