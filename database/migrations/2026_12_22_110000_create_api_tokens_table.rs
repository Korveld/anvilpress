use laravel::db::Transaction;

/// Users' tokens for the JSON API. The token itself is shown once and never stored: only its SHA-256 hash is, with the
/// first characters to tell tokens apart.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("api_tokens", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("name");
            table.string("hash").unique();
            table.string("prefix");
            table.string("access");
            table.timestamp("last_used_at").nullable();
            table.timestamp("expires_at").nullable();
            table.timestamps();
        })
        .await
}
