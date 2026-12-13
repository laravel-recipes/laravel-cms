use laravel::db::AnyTransaction;

// The resized copies WordPress made of each image, from its attachment metadata,
// such as `{"medium": {"file": "boiler-300x200.jpg", "width": 300, "height": 200,
// "mime_type": "image/jpeg"}}`. Files sit beside the original.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("media", |table| {
            table.json("sizes").nullable();
        })
        .await
}
