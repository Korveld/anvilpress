use laravel::prelude::*;
use laravel::view::View;

use crate::support::listings;
use crate::support::themes::{self, Template};

pub async fn show() -> laravel::Result<View> {
    let posts = listings::latest().await?;

    Ok(themes::current().await?.view(Template::Home, data! { posts }))
}
