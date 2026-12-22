use laravel::auth::Authenticated;
use laravel::db::Condition;
use laravel::http::{Created, NoContent};
use laravel::prelude::*;
use laravel::validation::Sometimes;
use serde::Serialize;

use crate::actions::taxonomies;
use crate::http::handlers::api::{self, List};
use crate::http::handlers::category_archives;
use crate::models::{Category, CategoryPolicy, Post, User};

#[laravel::query]
pub struct CategoryFilters {
    #[validate(max_length(100))]
    search: Option<String>,
    per_page: Option<u64>,
}

#[laravel::input]
#[validate(authorize(CategoryPolicy::create))]
pub struct StoreCategory {
    #[validate(required, max_length(100))]
    name: String,
    #[validate(max_length(255))]
    slug: Option<String>,
}

/// Fields left out stay as they are...
#[laravel::input]
#[validate(authorize(CategoryPolicy::update, route))]
pub struct UpdateCategory {
    #[validate(required, max_length(100))]
    name: Sometimes<String>,
    #[validate(max_length(255))]
    slug: Sometimes<Option<String>>,
}

#[derive(Debug, Serialize)]
pub struct CategoryEntry {
    id: u64,
    name: String,
    slug: String,
    url: String,
    /// How many published posts are in it...
    posts: u64,
}

pub async fn index(Query(filters): Query<CategoryFilters>) -> laravel::Result<Json<List<CategoryEntry>>> {
    let terms = Category::query()
        .filter(filters.search.as_deref().map(|search| Category::name.contains(search)))
        .with_count_where(Category::posts, Post::published())
        .order_by(Category::name)
        .order_by(Category::id)
        .paginate(api::per_page(filters.per_page, false))
        .await?;
    let entries = terms.items().iter().map(entry).collect::<laravel::Result<_>>()?;

    Ok(Json(List::of(&terms, entries)))
}

pub async fn show(category: Category) -> laravel::Result<Json<CategoryEntry>> {
    Ok(Json(found(Category::id.eq(category.id)).await?))
}

pub mod by_slug {
    use super::*;

    pub async fn show(Params(slug): Params<String>) -> laravel::Result<Json<CategoryEntry>> {
        Ok(Json(found(Category::slug.eq(slug)).await?))
    }
}

pub async fn store(Valid(form): Valid<StoreCategory>) -> laravel::Result<Created<CategoryEntry>> {
    let category = taxonomies::create_category(&form.name, form.slug.as_deref()).await?;

    Ok(Created(found(Category::id.eq(category.id)).await?))
}

pub async fn update(category: Category, Valid(form): Valid<UpdateCategory>) -> laravel::Result<Json<CategoryEntry>> {
    let name = form.name.present().cloned().unwrap_or_else(|| category.name.clone());
    let slug = form
        .slug
        .present()
        .cloned()
        .unwrap_or_else(|| Some(category.slug.clone()));
    let category = taxonomies::save_category(category, &name, slug.as_deref()).await?;

    Ok(Json(found(Category::id.eq(category.id)).await?))
}

/// Deletes the category for good; its posts stay and only lose the link...
pub async fn destroy(Authenticated(user): Authenticated<User>, category: Category) -> laravel::Result<NoContent> {
    user.authorize(CategoryPolicy::delete, &category).await?;

    category.delete().await?;

    Ok(NoContent)
}

async fn found(condition: Condition) -> laravel::Result<CategoryEntry> {
    let category = Category::query()
        .filter(condition)
        .with_count_where(Category::posts, Post::published())
        .first_or_fail()
        .await?;

    entry(&category)
}

fn entry(category: &Category) -> laravel::Result<CategoryEntry> {
    Ok(CategoryEntry {
        id: category.id,
        name: category.name.clone(),
        slug: category.slug.clone(),
        url: route!(category_archives::show, &category.slug)?,
        posts: category.posts.count(),
    })
}
