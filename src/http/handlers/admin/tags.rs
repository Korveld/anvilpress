use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use laravel::view::View;
use serde::Serialize;

use crate::actions::taxonomies;
use crate::http::handlers::admin::terms::{Taxonomy, TermFilters};
use crate::models::{Post, Tag, TagPolicy, User};

#[laravel::input]
#[validate(authorize(TagPolicy::create))]
pub struct StoreTag {
    #[validate(required, max_length(100))]
    name: String,
    #[validate(max_length(255))]
    slug: Option<String>,
}

#[laravel::input]
#[validate(authorize(TagPolicy::update, route))]
pub struct UpdateTag {
    #[validate(required, max_length(100))]
    name: String,
    #[validate(max_length(255))]
    slug: Option<String>,
}

/// A tag with the number of posts outside the trash that use it...
#[derive(Serialize)]
struct Row {
    term: Tag,
    posts: u64,
}

/// Lists tags with the form for adding one; htmx search requests get only the results block...
pub async fn index(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<View> {
    user.authorize(TagPolicy::view_any, ()).await?;

    let filters: TermFilters = request.query().await?;

    let terms = Tag::query()
        .filter(filters.search.as_deref().map(|search| Tag::name.contains(search)))
        .with_count_where(Tag::posts, Post::not_trashed())
        .order_by(Tag::name)
        .order_by(Tag::id)
        .paginate(20)
        .await?
        .appends(&filters)
        .map(|tag| Row {
            posts: tag.posts.count(),
            term: tag,
        });

    let partial = request.header("hx-target") == Some("results");

    Ok(view("admin.terms.index", data! { taxonomy => TAXONOMY, terms, filters }).fragment_if(partial, "results"))
}

pub async fn store(Valid(form): Valid<StoreTag>) -> laravel::Result<Redirect> {
    if taxonomies::tag_name_taken(&form.name, None).await? {
        invalid!(name => "Another tag already has this name.");
    }

    let slug = slug_for(form.slug.as_deref(), &form.name, None).await?;

    create!(Tag {
        name: &form.name,
        slug: &slug,
    })
    .await?;

    Ok(redirect!(index).with("status", "Tag added."))
}

pub async fn edit(Authenticated(user): Authenticated<User>, tag: Tag) -> laravel::Result<View> {
    user.authorize(TagPolicy::update, &tag).await?;

    let posts = tag.posts().query().filter(Post::not_trashed()).count().await?;

    Ok(view(
        "admin.terms.edit",
        data! { taxonomy => TAXONOMY, term => tag, posts },
    ))
}

pub async fn update(mut tag: Tag, Valid(form): Valid<UpdateTag>) -> laravel::Result<Redirect> {
    if taxonomies::tag_name_taken(&form.name, Some(tag.id)).await? {
        invalid!(name => "Another tag already has this name.");
    }

    let slug = slug_for(form.slug.as_deref(), &form.name, Some(tag.id)).await?;

    update!(tag {
        name: &form.name,
        slug: &slug,
    })
    .await?;

    Ok(redirect!(index).with("status", "Tag saved."))
}

/// Deletes the tag; its posts stay and only lose the link...
pub async fn destroy(Authenticated(user): Authenticated<User>, tag: Tag) -> laravel::Result<Redirect> {
    user.authorize(TagPolicy::delete, &tag).await?;

    tag.delete().await?;

    Ok(redirect!(index).with("status", "Tag deleted. Its posts were kept."))
}

const TAXONOMY: Taxonomy = Taxonomy {
    name: "tags",
    title: "Tags",
    one: "tag",
};

/// A slug the editor typed must be free; without one, the name's slug gets a numeric suffix when taken...
async fn slug_for(typed: Option<&str>, name: &str, except: Option<u64>) -> laravel::Result<String> {
    let Some(typed) = typed.filter(|slug| !slug.trim().is_empty()) else {
        return taxonomies::unique_tag_slug(name, except).await;
    };

    let slug = typed.slug();

    if slug.is_empty() {
        invalid!(slug => "The slug needs at least one letter or number.");
    }

    if taxonomies::tag_slug_taken(&slug, except).await? {
        invalid!(slug => "Another tag already uses this slug.");
    }

    Ok(slug)
}
