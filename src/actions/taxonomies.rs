use laravel::prelude::*;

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
