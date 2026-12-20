use laravel::db::{self, Transaction};

use crate::support::blocks::{self, Document};
use crate::support::search;

/// A post's content is a jsonb block document, which a full-text index can't read; `search_text` keeps it as plain
/// text, refreshed whenever the post is saved (`Post`'s hooks), with a full-text index in the site's language...
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("posts", |table| {
            table.text("search_text").default("");
        })
        .await?;

    // An earlier migration ran `SELECT id, content FROM posts` on this connection when `content` was text, and
    // PostgreSQL refuses a cached plan whose result type changed, so this query reads it under another name...
    for row in db::query!("SELECT id, content AS document FROM posts").select().await? {
        let id: i64 = row.try_get("id")?;
        let document: Document = serde_json::from_value(row.try_get("document")?)?;
        let text = blocks::to_plain_text(&document);
        db::query!("UPDATE posts SET search_text = {text} WHERE id = {id}").update().await?;
    }

    let language: Option<String> = db::query!("SELECT value FROM settings WHERE key = 'language'")
        .select_one()
        .await?
        .map(|row| row.try_get("value"))
        .transpose()?;

    search::create_index(tx, language.as_deref().unwrap_or("en")).await
}
