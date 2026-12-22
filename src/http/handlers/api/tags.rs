use laravel::auth::Authenticated;
use laravel::db::Condition;
use laravel::http::{Created, NoContent};
use laravel::prelude::*;
use laravel::validation::Sometimes;
use serde::Serialize;

use crate::actions::taxonomies;
use crate::http::handlers::api::{self, List};
use crate::http::handlers::tag_archives;
use crate::models::{Post, Tag, TagPolicy, User};

#[laravel::query]
pub struct TagFilters {
    #[validate(max_length(100))]
    search: Option<String>,
    per_page: Option<u64>,
}

#[laravel::input]
#[validate(authorize(TagPolicy::create))]
pub struct StoreTag {
    #[validate(required, max_length(100))]
    name: String,
    #[validate(max_length(255))]
    slug: Option<String>,
}

/// Fields left out stay as they are...
#[laravel::input]
#[validate(authorize(TagPolicy::update, route))]
pub struct UpdateTag {
    #[validate(required, max_length(100))]
    name: Sometimes<String>,
    #[validate(max_length(255))]
    slug: Sometimes<Option<String>>,
}

#[derive(Debug, Serialize)]
pub struct TagEntry {
    id: u64,
    name: String,
    slug: String,
    url: String,
    /// How many published posts are in it...
    posts: u64,
}

pub async fn index(Query(filters): Query<TagFilters>) -> laravel::Result<Json<List<TagEntry>>> {
    let terms = Tag::query()
        .filter(filters.search.as_deref().map(|search| Tag::name.contains(search)))
        .with_count_where(Tag::posts, Post::published())
        .order_by(Tag::name)
        .order_by(Tag::id)
        .paginate(api::per_page(filters.per_page, false))
        .await?;
    let entries = terms.items().iter().map(entry).collect::<laravel::Result<_>>()?;

    Ok(Json(List::of(&terms, entries)))
}

pub async fn show(tag: Tag) -> laravel::Result<Json<TagEntry>> {
    Ok(Json(found(Tag::id.eq(tag.id)).await?))
}

pub mod by_slug {
    use super::*;

    pub async fn show(Params(slug): Params<String>) -> laravel::Result<Json<TagEntry>> {
        Ok(Json(found(Tag::slug.eq(slug)).await?))
    }
}

pub async fn store(Valid(form): Valid<StoreTag>) -> laravel::Result<Created<TagEntry>> {
    let tag = taxonomies::create_tag(&form.name, form.slug.as_deref()).await?;

    Ok(Created(found(Tag::id.eq(tag.id)).await?))
}

pub async fn update(tag: Tag, Valid(form): Valid<UpdateTag>) -> laravel::Result<Json<TagEntry>> {
    let name = form.name.present().cloned().unwrap_or_else(|| tag.name.clone());
    let slug = form.slug.present().cloned().unwrap_or_else(|| Some(tag.slug.clone()));
    let tag = taxonomies::save_tag(tag, &name, slug.as_deref()).await?;

    Ok(Json(found(Tag::id.eq(tag.id)).await?))
}

/// Deletes the tag for good; its posts stay and only lose the link...
pub async fn destroy(Authenticated(user): Authenticated<User>, tag: Tag) -> laravel::Result<NoContent> {
    user.authorize(TagPolicy::delete, &tag).await?;

    tag.delete().await?;

    Ok(NoContent)
}

async fn found(condition: Condition) -> laravel::Result<TagEntry> {
    let tag = Tag::query()
        .filter(condition)
        .with_count_where(Tag::posts, Post::published())
        .first_or_fail()
        .await?;

    entry(&tag)
}

fn entry(tag: &Tag) -> laravel::Result<TagEntry> {
    Ok(TagEntry {
        id: tag.id,
        name: tag.name.clone(),
        slug: tag.slug.clone(),
        url: route!(tag_archives::show, &tag.slug)?,
        posts: tag.posts.count(),
    })
}
