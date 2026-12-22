use laravel::db::Transaction;

/// What an admin decided about each installed plugin: turned on or not, with which permissions confirmed, and its
/// settings (secret ones encrypted). Plugins themselves are folders, read when the application starts; a row stays
/// when its folder goes, so the plugin comes back as it was.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("plugins", |table| {
            table.id();
            table.string("slug").unique();
            table.boolean("enabled").default(false);
            table.jsonb("permissions").default("[]");
            table.jsonb("settings").default("{}");
            table.text("secrets").nullable();
            table.timestamp("failed_at").nullable();
            table.text("last_error").nullable();
            table.timestamps();
        })
        .await
}
