use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{Category, Tag};
use crate::support::like;

/// Turns `source` into a slug no other category uses, adding `-2`, `-3`, … when it's taken...
pub async fn unique_category_slug(source: &str, except: Option<u64>) -> laravel::Result<String> {
    let base = base_slug(source, "category");
    let mut candidate = base.clone();
    let mut suffix = 2;

    while category_slug_taken(&candidate, except).await? {
        candidate = format!("{base}-{suffix}");
        suffix += 1;
    }

    Ok(candidate)
}

pub async fn category_slug_taken(slug: &str, except: Option<u64>) -> laravel::Result<bool> {
    Category::query()
        .filter(Category::slug.eq(slug))
        .filter(except.map(|id| Category::id.ne(id)))
        .exists()
        .await
}

/// Whether another category has this name, ignoring case, so the editor never offers two chips that read the same...
pub async fn category_name_taken(name: &str, except: Option<u64>) -> laravel::Result<bool> {
    Category::query()
        .filter(Category::name.like(like::exactly(name)))
        .filter(except.map(|id| Category::id.ne(id)))
        .exists()
        .await
}

/// Turns `source` into a slug no other tag uses, adding `-2`, `-3`, … when it's taken...
pub async fn unique_tag_slug(source: &str, except: Option<u64>) -> laravel::Result<String> {
    let base = base_slug(source, "tag");
    let mut candidate = base.clone();
    let mut suffix = 2;

    while tag_slug_taken(&candidate, except).await? {
        candidate = format!("{base}-{suffix}");
        suffix += 1;
    }

    Ok(candidate)
}

pub async fn tag_slug_taken(slug: &str, except: Option<u64>) -> laravel::Result<bool> {
    Tag::query()
        .filter(Tag::slug.eq(slug))
        .filter(except.map(|id| Tag::id.ne(id)))
        .exists()
        .await
}

/// Whether another tag has this name, ignoring case...
pub async fn tag_name_taken(name: &str, except: Option<u64>) -> laravel::Result<bool> {
    Tag::query()
        .filter(Tag::name.like(like::exactly(name)))
        .filter(except.map(|id| Tag::id.ne(id)))
        .exists()
        .await
}

fn base_slug(source: &str, fallback: &str) -> String {
    match source.slug() {
        slug if slug.is_empty() => fallback.to_owned(),
        slug => slug,
    }
}

pub async fn create_category(name: &str, slug: Option<&str>) -> laravel::Result<Category> {
    if category_name_taken(name, None).await? {
        invalid!(name => "Another category already has this name.");
    }
    let slug = category_slug(slug, name, None).await?;

    create!(Category {
        name: name,
        slug: &slug,
    })
    .await
}

pub async fn save_category(mut category: Category, name: &str, slug: Option<&str>) -> laravel::Result<Category> {
    if category_name_taken(name, Some(category.id)).await? {
        invalid!(name => "Another category already has this name.");
    }
    let slug = category_slug(slug, name, Some(category.id)).await?;

    update!(category {
        name: name,
        slug: &slug,
    })
    .await?;

    Ok(category)
}

/// A slug someone typed must be free; without one, the name's slug gets a numeric suffix when taken...
async fn category_slug(typed: Option<&str>, name: &str, except: Option<u64>) -> laravel::Result<String> {
    let Some(typed) = typed.filter(|slug| !slug.trim().is_empty()) else {
        return unique_category_slug(name, except).await;
    };

    let slug = typed.slug();

    if slug.is_empty() {
        invalid!(slug => "The slug needs at least one letter or number.");
    }

    if category_slug_taken(&slug, except).await? {
        invalid!(slug => "Another category already uses this slug.");
    }

    Ok(slug)
}

pub async fn create_tag(name: &str, slug: Option<&str>) -> laravel::Result<Tag> {
    if tag_name_taken(name, None).await? {
        invalid!(name => "Another tag already has this name.");
    }
    let slug = tag_slug(slug, name, None).await?;

    create!(Tag {
        name: name,
        slug: &slug,
    })
    .await
}

pub async fn save_tag(mut tag: Tag, name: &str, slug: Option<&str>) -> laravel::Result<Tag> {
    if tag_name_taken(name, Some(tag.id)).await? {
        invalid!(name => "Another tag already has this name.");
    }
    let slug = tag_slug(slug, name, Some(tag.id)).await?;

    update!(tag {
        name: name,
        slug: &slug,
    })
    .await?;

    Ok(tag)
}

/// A slug someone typed must be free; without one, the name's slug gets a numeric suffix when taken...
async fn tag_slug(typed: Option<&str>, name: &str, except: Option<u64>) -> laravel::Result<String> {
    let Some(typed) = typed.filter(|slug| !slug.trim().is_empty()) else {
        return unique_tag_slug(name, except).await;
    };

    let slug = typed.slug();

    if slug.is_empty() {
        invalid!(slug => "The slug needs at least one letter or number.");
    }

    if tag_slug_taken(&slug, except).await? {
        invalid!(slug => "Another tag already uses this slug.");
    }

    Ok(slug)
}
