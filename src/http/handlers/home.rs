use laravel::prelude::*;
use laravel::view::View;

use crate::models::Post;
use crate::support::themes::{self, Template};

pub async fn show() -> laravel::Result<View> {
    let posts = Post::query()
        .filter(Post::published())
        .order_by(Post::published_at.desc())
        .order_by(Post::id.desc())
        .limit(10)
        .get()
        .await?;

    Ok(themes::current().await?.view(Template::Home, data! { posts }))
}
