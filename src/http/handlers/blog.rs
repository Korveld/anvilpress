use laravel::head::schema::{BlogPosting, Person};
use laravel::head::{self, Head, OgImage, OgType, TwitterCard};
use laravel::prelude::*;
use laravel::view::{Html, View};

use crate::http::handlers::home;
use crate::models::{Post, SiteSettings};
use crate::support::hooks::catalog::{self, Destination, Kind, Meta, PostAfterContent, PostBeforeContent, Rendering};
use crate::support::hooks::{self, SLOTS};
use crate::support::listings::{self, Featured};
use crate::support::seo;
use crate::support::themes::{self, Template};

/// The latest posts when the home page shows a page; otherwise they're on the home page, so `/blog` goes there...
pub async fn index(request: Request) -> laravel::Result<Response> {
    if SiteSettings::current().await?.front_page().await?.is_none() {
        let home = route!(home::show)?;
        let target = match request.uri().query() {
            Some(query) => format!("{home}?{query}"),
            None => home,
        };
        return Ok(Redirect::to(target).permanent().into_response());
    }

    let feed = listings::latest().await?;
    head::merge(Head::new().title(seo::list_title("Latest posts", &feed.pagination)));
    hooks::head(Template::Home.kind(), None).await?;
    let theme = themes::current().await?;

    Ok(theme
        .view(
            Template::Home,
            data! { posts => feed.posts, pagination => feed.pagination },
        )
        .into_response())
}

pub async fn show(Params(slug): Params<String>) -> laravel::Result<View> {
    let post = Post::query()
        .filter(Post::slug.eq(slug) & Post::published())
        .with((Post::author, Post::featured_media, Post::categories, Post::tags))
        .first_or_fail()
        .await?;

    let featured = match &*post.featured_media {
        Some(media) => Featured::full(media).await?,
        None => None,
    };

    let rendering = Rendering {
        destination: Destination::Site,
        kind: Some(Kind::Post),
        id: Some(post.id),
        meta: Meta::new(),
    };
    let body = Html::raw(hooks::render_content(&post.content, &rendering).await?);
    let slots =
        hooks::content_slots::<PostBeforeContent, PostAfterContent>(async || catalog::entry_of_post(&post).await)
            .await?;
    let description = hooks::excerpt(&post).await?;
    let canonical_url = route!(show, &post.slug)?;
    head::merge(post_head(&post, &description, &canonical_url, featured.as_ref()));
    hooks::head(Template::Single(&post.slug).kind(), Some(post.id)).await?;

    let theme = themes::current().await?;

    Ok(theme
        .view(
            Template::Single(&post.slug),
            data! { post, description, featured, canonical_url },
        )
        .with_html("body", body)
        .with_value(SLOTS, slots.into_template_value()))
}

/// A post is an article to link previews and a `BlogPosting` to search engines...
fn post_head(post: &Post, description: &str, url: &str, featured: Option<&Featured>) -> Head {
    let mut posting = BlogPosting::new()
        .headline(&post.title)
        .url(url)
        .author(Person::new().name(&post.author.name))
        .date_modified(post.updated_at);
    if !description.is_empty() {
        posting = posting.description(description);
    }
    if let Some(published_at) = post.published_at {
        posting = posting.date_published(published_at);
    }

    let mut head = Head::new().title(&post.title).og_type(OgType::Article);
    if !description.is_empty() {
        head = head.description(description);
    }
    if let Some(featured) = featured {
        let mut image = OgImage::new(&featured.url).alt(&post.title);
        if let (Some(width), Some(height)) = (featured.width, featured.height) {
            image = image.size(width.unsigned_abs(), height.unsigned_abs());
        }
        head = head.og_image(image).twitter_card(TwitterCard::SummaryLargeImage);
        posting = posting.image(&featured.url);
    }

    head.schema(posting)
}
