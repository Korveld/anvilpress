use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use laravel::view::View;
use serde::Serialize;

use crate::actions::taxonomies;
use crate::http::handlers::admin::terms::{Taxonomy, TermFilters};
use crate::models::{Category, CategoryPolicy, Post, User};

#[laravel::input]
#[validate(authorize(CategoryPolicy::create))]
pub struct StoreCategory {
    #[validate(required, max_length(100))]
    name: String,
    #[validate(max_length(255))]
    slug: Option<String>,
}

#[laravel::input]
#[validate(authorize(CategoryPolicy::update, route))]
pub struct UpdateCategory {
    #[validate(required, max_length(100))]
    name: String,
    #[validate(max_length(255))]
    slug: Option<String>,
}

/// A category with the number of posts outside the trash that use it...
#[derive(Serialize)]
struct Row {
    term: Category,
    posts: u64,
}

/// Lists categories with the form for adding one; htmx search requests get only the results block...
pub async fn index(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<View> {
    user.authorize(CategoryPolicy::view_any, ()).await?;

    let filters: TermFilters = request.query().await?;

    let terms = Category::query()
        .filter(filters.search.as_deref().map(|search| Category::name.contains(search)))
        .with_count_where(Category::posts, Post::not_trashed())
        .order_by(Category::name)
        .order_by(Category::id)
        .paginate(20)
        .await?
        .appends(&filters)
        .map(|category| Row {
            posts: category.posts.count(),
            term: category,
        });

    let partial = request.header("hx-target") == Some("results");

    Ok(view("admin.terms.index", data! { taxonomy => TAXONOMY, terms, filters }).fragment_if(partial, "results"))
}

pub async fn store(Valid(form): Valid<StoreCategory>) -> laravel::Result<Redirect> {
    if taxonomies::category_name_taken(&form.name, None).await? {
        invalid!(name => "Another category already has this name.");
    }

    let slug = slug_for(form.slug.as_deref(), &form.name, None).await?;

    create!(Category {
        name: &form.name,
        slug: &slug,
    })
    .await?;

    Ok(redirect!(index).with("status", "Category added."))
}

pub async fn edit(Authenticated(user): Authenticated<User>, category: Category) -> laravel::Result<View> {
    user.authorize(CategoryPolicy::update, &category).await?;

    let posts = category.posts().query().filter(Post::not_trashed()).count().await?;

    Ok(view(
        "admin.terms.edit",
        data! { taxonomy => TAXONOMY, term => category, posts },
    ))
}

pub async fn update(mut category: Category, Valid(form): Valid<UpdateCategory>) -> laravel::Result<Redirect> {
    if taxonomies::category_name_taken(&form.name, Some(category.id)).await? {
        invalid!(name => "Another category already has this name.");
    }

    let slug = slug_for(form.slug.as_deref(), &form.name, Some(category.id)).await?;

    update!(category {
        name: &form.name,
        slug: &slug,
    })
    .await?;

    Ok(redirect!(index).with("status", "Category saved."))
}

/// Deletes the category; its posts stay and only lose the link...
pub async fn destroy(Authenticated(user): Authenticated<User>, category: Category) -> laravel::Result<Redirect> {
    user.authorize(CategoryPolicy::delete, &category).await?;

    category.delete().await?;

    Ok(redirect!(index).with("status", "Category deleted. Its posts were kept."))
}

const TAXONOMY: Taxonomy = Taxonomy {
    name: "categories",
    title: "Categories",
    one: "category",
};

/// A slug the editor typed must be free; without one, the name's slug gets a numeric suffix when taken...
async fn slug_for(typed: Option<&str>, name: &str, except: Option<u64>) -> laravel::Result<String> {
    let Some(typed) = typed.filter(|slug| !slug.trim().is_empty()) else {
        return taxonomies::unique_category_slug(name, except).await;
    };

    let slug = typed.slug();

    if slug.is_empty() {
        invalid!(slug => "The slug needs at least one letter or number.");
    }

    if taxonomies::category_slug_taken(&slug, except).await? {
        invalid!(slug => "Another category already uses this slug.");
    }

    Ok(slug)
}
