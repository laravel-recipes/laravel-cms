use laravel::db::AnyTransaction;

// WordPress's autosave revision: one copy per entry and user of what they're
// typing into an entry that doesn't autosave into itself, such as a published
// post or someone else's draft, kept apart so the live entry doesn't change.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("entry_autosaves", |table| {
            table.id();
            table.big_integer("entry_id").unsigned();
            table.big_integer("author_id").unsigned();
            table.text("title");
            table.long_text("content");
            table.timestamp("updated_at");
            table.unique(["entry_id", "author_id"]);
        })
        .await
}
