use laravel::db::Transaction;

/// Who did what in the admin and when. The user's and the subject's names are copied into each entry, so it still
/// reads when the user or the subject is gone; entries never change once written...
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("activity_log", |table| {
            table.id();
            table.foreign_id("user_id").nullable().constrained().null_on_delete();
            table.string("user_name").nullable();
            table.string("action");
            table.string("subject_type").nullable();
            table.big_integer("subject_id").unsigned().nullable();
            table.string("subject_label").default("");
            table.jsonb("details").default("{}");
            table.ip_address("ip").nullable();
            table.string("user_agent").nullable();
            table.timestamp("created_at").use_current();

            table.index(["created_at"]);
            table.index(["action"]);
            table.index(["subject_type", "subject_id"]);
        })
        .await
}
