use laravel::db::AnyTransaction;

// Imported users' WordPress hashes, kept apart from `password` so the CMS's own
// hashes are stock Laravel bcrypt. Logging in once replaces it with one.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("legacy_password").nullable();
        })
        .await?;

    // Until now the importer wrote WordPress hashes into `password`.
    tx.query("UPDATE users SET legacy_password = password, password = '' WHERE password <> ''")
        .statement()
        .await?;
    Ok(())
}
