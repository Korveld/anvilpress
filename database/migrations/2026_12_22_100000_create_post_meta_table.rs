use laravel::db::{Transaction, col};

/// What plugins' panels hold for a post or a page, a row for each field; it goes with the post or page...
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("post_meta", |table| {
            table.id();
            table.foreign_id("post_id").nullable().constrained().cascade_on_delete();
            table.foreign_id("page_id").nullable().constrained().cascade_on_delete();
            table.string("plugin");
            table.string("key");
            table.jsonb("value");
            table.timestamps();

            table.unique(["post_id", "plugin", "key"]);
            table.unique(["page_id", "plugin", "key"]);
            table.check(
                "post_meta_owner_check",
                (col("post_id").is_null() & col("page_id").is_not_null())
                    | (col("post_id").is_not_null() & col("page_id").is_null()),
            );
        })
        .await
}
