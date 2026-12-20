use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::view::View;
use serde::Serialize;

use crate::http::handlers::{blog, category_archives, tag_archives};
use crate::models::{Category, Page, Post, SiteSettings, Tag};

/// An address search engines should know about, with when it last changed...
#[derive(Serialize)]
struct Entry {
    url: String,
    modified: Option<Timestamp>,
}

/// `/sitemap.xml`: the home page, the blog, published posts and pages, and the categories and tags that have
/// published posts. A site that discourages search engines has none...
pub async fn show() -> laravel::Result<View> {
    let site = SiteSettings::current().await?;
    if site.discourage_search_engines {
        laravel::abort!(404);
    }

    let posts = Post::query()
        .filter(Post::published())
        .order_by(Post::published_at.desc())
        .order_by(Post::id.desc())
        .get()
        .await?;
    let latest = posts.iter().map(|post| post.updated_at).max();

    let mut entries = vec![Entry {
        url: laravel::url::to("/"),
        modified: latest,
    }];
    if site.front_page().await?.is_some() {
        entries.push(Entry {
            url: route!(blog::index)?,
            modified: latest,
        });
    }

    for post in &posts {
        entries.push(Entry {
            url: route!(blog::show, &post.slug)?,
            modified: Some(post.updated_at),
        });
    }

    let mut pages: Vec<(Page, String)> = Page::published_paths()
        .await?
        .into_values()
        .filter(|(_, path)| path != "/")
        .collect();
    pages.sort_by(|(_, a), (_, b)| a.cmp(b));
    for (page, path) in pages {
        entries.push(Entry {
            url: laravel::url::to(&path),
            modified: Some(page.updated_at),
        });
    }

    for category in Category::query().order_by(Category::slug).get().await? {
        let modified = latest_post_in(Post::categories.exists_where(Category::id.eq(category.id))).await?;
        if modified.is_some() {
            entries.push(Entry {
                url: route!(category_archives::show, &category.slug)?,
                modified,
            });
        }
    }
    for tag in Tag::query().order_by(Tag::slug).get().await? {
        let modified = latest_post_in(Post::tags.exists_where(Tag::id.eq(tag.id))).await?;
        if modified.is_some() {
            entries.push(Entry {
                url: route!(tag_archives::show, &tag.slug)?,
                modified,
            });
        }
    }

    Ok(view("seo.sitemap", data! { entries }).with_header("content-type", "application/xml; charset=utf-8"))
}

/// When the newest change to a published post matching `condition` happened; none when no published post matches...
async fn latest_post_in(condition: laravel::db::Condition) -> laravel::Result<Option<Timestamp>> {
    Ok(Post::query()
        .filter(Post::published() & condition)
        .order_by(Post::updated_at.desc())
        .first()
        .await?
        .map(|post| post.updated_at))
}
