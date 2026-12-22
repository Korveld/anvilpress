use laravel::model::{create, update};
use laravel::time::Timestamp;

use crate::models::{Page, Post, PostMeta};
use crate::support::activity::{self, Subject};
use crate::support::hooks::catalog::Kind;
use crate::support::plugins::meta::Change;

/// Keeps what plugins' panels hold for a new post or page; that it was created says enough in the activity log...
pub async fn store(kind: Kind, id: u64, changes: &[Change]) -> laravel::Result<()> {
    for change in changes {
        let row = PostMeta::query()
            .filter(match kind {
                Kind::Post => PostMeta::post_id.eq(id),
                Kind::Page => PostMeta::page_id.eq(id),
            })
            .filter(PostMeta::plugin.eq(&change.plugin) & PostMeta::key.eq(&change.key))
            .first()
            .await?;

        match (row, &change.value) {
            (Some(mut row), Some(value)) => update!(row { value: value }).await?,
            (Some(row), None) => row.delete().await?,
            (None, Some(value)) => {
                create!(PostMeta {
                    post_id: (kind == Kind::Post).then_some(id),
                    page_id: (kind == Kind::Page).then_some(id),
                    plugin: &change.plugin,
                    key: &change.key,
                    value: value,
                })
                .await?;
            }
            (None, None) => {}
        }
    }

    Ok(())
}

/// Saves what changed in the panels of a post that was at `before` when the request came. The change is the post's:
/// when nothing else of it changed, its date moves, which tells `post.saved` and retires the cached pages...
pub async fn save_for_post(post: &mut Post, before: Timestamp, changes: &[Change]) -> laravel::Result<()> {
    if changes.is_empty() {
        return Ok(());
    }

    store(Kind::Post, post.id, changes).await?;
    if post.updated_at == before {
        update!(post {
            updated_at: laravel::now()
        })
        .await?;
    }

    log("post.updated", Subject::from(&*post), changes).await
}

pub async fn save_for_page(page: &mut Page, before: Timestamp, changes: &[Change]) -> laravel::Result<()> {
    if changes.is_empty() {
        return Ok(());
    }

    store(Kind::Page, page.id, changes).await?;
    if page.updated_at == before {
        update!(page {
            updated_at: laravel::now()
        })
        .await?;
    }

    log("page.updated", Subject::from(&*page), changes).await
}

async fn log(action: &str, subject: Subject, changes: &[Change]) -> laravel::Result<()> {
    let fields: Vec<String> = changes
        .iter()
        .map(|change| format!("{}.{}", change.plugin, change.key))
        .collect();
    let fields: Vec<&str> = fields.iter().map(String::as_str).collect();

    activity::record_changes(action, subject, &fields).await
}
