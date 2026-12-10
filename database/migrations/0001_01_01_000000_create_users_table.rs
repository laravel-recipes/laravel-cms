use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("users", |table| {
            // Imported users keep their WordPress IDs, so authorship survives the import.
            table.id();
            table.string("login").unique();
            table.string("name");
            table.string("email").unique();
            // Empty for imported users until they first log in; see `legacy_password`.
            table.string("password");
            table.string("role").default("subscriber");
            table.remember_token();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("sessions", |table| {
            table.string("id").primary();
            table.big_integer("user_id").nullable().index();
            table.string("ip_address").length(45).nullable();
            table.text("user_agent").nullable();
            table.long_text("payload");
            table.timestamp("last_activity").index();
        })
        .await
}
