use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::validation::invalid;
use laravel::view::View;

use crate::actions::pages::Tree;
use crate::models::{MAX_POSTS_PER_PAGE, Page, SettingsPolicy, SiteSettings, User};

/// The Reading settings, as WordPress has them: what the home page shows and how long lists of posts are...
#[laravel::input]
#[validate(authorize(SettingsPolicy::manage))]
pub struct UpdateReading {
    #[validate(required, one_of(["posts", "page"]))]
    front_page: String,
    front_page_id: Option<u64>,
    #[validate(required, between(1, 100))]
    posts_per_page: u64,
    #[serde(default)]
    feed_full_text: bool,
    #[serde(default)]
    discourage_search_engines: bool,
}

pub async fn edit(Authenticated(user): Authenticated<User>) -> laravel::Result<View> {
    user.authorize(SettingsPolicy::manage, ()).await?;

    let settings = SiteSettings::load().await?;
    let pages = page_choices().await?;
    let max_posts_per_page = MAX_POSTS_PER_PAGE;

    Ok(view(
        "admin.settings.reading",
        data! { settings, pages, max_posts_per_page },
    ))
}

pub async fn update(Valid(form): Valid<UpdateReading>) -> laravel::Result<Redirect> {
    let front_page_id = match form.front_page.as_str() {
        "page" => match form.front_page_id {
            Some(id)
                if Page::query()
                    .filter(Page::id.eq(id) & Page::published())
                    .exists()
                    .await? =>
            {
                Some(id)
            }
            _ => invalid!(front_page_id => "Choose a published page for the home page."),
        },
        _ => None,
    };

    SiteSettings {
        front_page_id,
        posts_per_page: form.posts_per_page,
        feed_full_text: form.feed_full_text,
        discourage_search_engines: form.discourage_search_engines,
        ..SiteSettings::load().await?
    }
    .save()
    .await?;

    Ok(redirect!(edit).with("status", "Settings saved."))
}

/// The published pages as `[id, label]` choices, nested pages indented under their parents...
async fn page_choices() -> laravel::Result<Vec<(String, String)>> {
    let tree = Tree::new(Page::query().filter(Page::published()).get().await?);

    Ok(tree
        .outline()
        .into_iter()
        .map(|(depth, page)| (page.id.to_string(), format!("{}{}", "— ".repeat(depth), page.title)))
        .collect())
}
