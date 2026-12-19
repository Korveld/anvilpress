use laravel::db::{self, Transaction};

use crate::support::blocks::{self, Document};

const EMPTY_DOCUMENT: &str = r#"{"version":1,"blocks":[]}"#;

/// Posts and pages were Markdown until 0.0.4; they become block documents. What has no block of its own (tables,
/// raw HTML) is kept as a classic block, so every post renders as it did.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for table in ["posts", "pages"] {
        tx.schema()
            .alter(table, |table| {
                table.jsonb("blocks").nullable();
            })
            .await?;
    }

    for row in db::query!("SELECT id, content FROM posts").select().await? {
        let (id, document) = converted(&row)?;
        db::query!("UPDATE posts SET blocks = {document} WHERE id = {id}").update().await?;
    }

    for row in db::query!("SELECT id, content FROM pages").select().await? {
        let (id, document) = converted(&row)?;
        db::query!("UPDATE pages SET blocks = {document} WHERE id = {id}").update().await?;
    }

    for table in ["posts", "pages"] {
        tx.schema()
            .alter(table, |table| {
                table.drop_column("content");
            })
            .await?;
        tx.schema()
            .alter(table, |table| {
                table.rename_column("blocks", "content");
            })
            .await?;
        tx.schema()
            .alter(table, |table| {
                table.jsonb("content").default(EMPTY_DOCUMENT).change();
            })
            .await?;
    }

    Ok(())
}

fn converted(row: &db::Row) -> laravel::Result<(i64, Document)> {
    let id: i64 = row.try_get("id")?;
    let markdown: String = row.try_get("content")?;

    Ok((id, blocks::from_markdown(&markdown)))
}
