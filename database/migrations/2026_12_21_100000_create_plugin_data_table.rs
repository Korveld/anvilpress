use laravel::db::Transaction;

/// Each plugin's own key-value storage (the `storage` permission): a plugin reads and writes only its own keys...
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("plugin_data", |table| {
            table.id();
            table.string("plugin");
            table.string("key");
            table.jsonb("value");
            table.timestamps();

            table.unique(["plugin", "key"]);
        })
        .await
}
