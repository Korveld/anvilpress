use laravel::head::{self, Head};
use laravel::prelude::*;
use laravel::view::{Html, View};
use percent_encoding::percent_decode_str;
use serde::Serialize;

use crate::models::{Page, SiteSettings};
use crate::support::hooks::catalog::{self, Destination, Kind, Meta, PageAfterContent, PageBeforeContent, Rendering};
use crate::support::hooks::{self, SLOTS};
use crate::support::themes::{self, Template};

/// A link to another page: an ancestor in the breadcrumbs or a subpage...
#[derive(Serialize)]
pub struct PageLink {
    title: String,
    url: String,
}

/// A page at the path of its ancestors' slugs, such as `/company/team`. It's the site's fallback, so every other
/// route and every file in `public/` comes first. A page whose ancestor isn't published is hidden with it...
pub async fn show(request: Request) -> laravel::Result<Response> {
    let path = request.path();
    let trimmed = path.trim_end_matches('/');
    let Some(slugs) = slugs(trimmed) else {
        laravel::abort!(404);
    };

    if trimmed.len() != path.len() {
        let target = match request.uri().query() {
            Some(query) => format!("{trimmed}?{query}"),
            None => trimmed.to_owned(),
        };
        return Ok(Redirect::to(target).permanent().into_response());
    }

    let mut trail: Vec<Page> = Vec::with_capacity(slugs.len());
    for slug in slugs {
        let parent_id = trail.last().map(|parent| parent.id);
        let page = Page::query()
            .filter(Page::published() & Page::parent_id.eq(parent_id) & Page::slug.eq(slug))
            .first()
            .await?
            .or_abort(404)?;
        trail.push(page);
    }
    let page = trail.pop().or_abort(404)?;

    // The page the home page shows has one address, the home page's...
    if SiteSettings::current().await?.front_page_id == Some(page.id) {
        return Ok(Redirect::to("/").permanent().into_response());
    }

    let mut url = String::new();
    let breadcrumbs: Vec<PageLink> = trail
        .into_iter()
        .map(|ancestor| {
            url = format!("{url}/{}", ancestor.slug);
            PageLink {
                title: ancestor.title,
                url: laravel::url::to(&url),
            }
        })
        .collect();

    let template = Template::Page(&page.slug.clone());
    Ok(render(page, trimmed, breadcrumbs, template).await?.into_response())
}

/// Renders a page found at `path` with its breadcrumbs and its published subpages...
pub async fn render(
    page: Page,
    path: &str,
    breadcrumbs: Vec<PageLink>,
    template: Template<'_>,
) -> laravel::Result<View> {
    let base = path.trim_end_matches('/');
    let children: Vec<PageLink> = Page::query()
        .filter(Page::published() & Page::parent_id.eq(page.id))
        .order_by(Page::title.asc())
        .get()
        .await?
        .into_iter()
        .map(|child| PageLink {
            url: laravel::url::to(&format!("{base}/{}", child.slug)),
            title: child.title,
        })
        .collect();

    let rendering = Rendering {
        destination: Destination::Site,
        kind: Some(Kind::Page),
        id: Some(page.id),
        meta: Meta::new(),
    };
    let body = Html::raw(hooks::render_content(&page.content, &rendering).await?);
    let slots =
        hooks::content_slots::<PageBeforeContent, PageAfterContent>(async || catalog::entry_of_page(&page).await)
            .await?;
    let description = page.summary();
    let mut head = Head::new().title(&page.title);
    if !description.is_empty() {
        head = head.description(&description);
    }
    head::merge(head);
    hooks::head(template.kind(), Some(page.id)).await?;
    let theme = themes::current().await?;

    Ok(theme
        .view(template, data! { page, description, breadcrumbs, children })
        .with_html("body", body)
        .with_value(SLOTS, slots.into_template_value()))
}

/// The decoded slugs of a path such as `/company/team`; none when a segment is empty or not UTF-8...
fn slugs(path: &str) -> Option<Vec<String>> {
    let path = path.strip_prefix('/')?;
    if path.is_empty() {
        return None;
    }

    path.split('/')
        .map(|segment| {
            let slug = percent_decode_str(segment).decode_utf8().ok()?;
            (!slug.is_empty()).then(|| slug.into_owned())
        })
        .collect()
}
