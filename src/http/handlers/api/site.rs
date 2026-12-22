use laravel::prelude::*;
use serde::Serialize;

use crate::models::SiteSettings;

#[derive(Debug, Serialize)]
pub struct Site {
    name: String,
    description: String,
    url: String,
    language: String,
    timezone: String,
    /// The page the home page shows; none when it lists the latest posts...
    front_page_id: Option<u64>,
    posts_per_page: u64,
}

pub async fn show() -> laravel::Result<Json<Site>> {
    let settings = SiteSettings::current().await?;
    let front_page_id = settings.front_page().await?.map(|page| page.id);

    Ok(Json(Site {
        name: settings.name,
        description: settings.description,
        url: laravel::url::to("/"),
        language: settings.language,
        timezone: settings.timezone,
        front_page_id,
        posts_per_page: settings.posts_per_page,
    }))
}
