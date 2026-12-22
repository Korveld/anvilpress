use laravel::auth::Authenticated;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use laravel::view::View;
use serde::Serialize;

use crate::http::handlers::admin::{pages, posts};
use crate::models::{Media, Page, PagePolicy, Post, Role, SiteSettings, Status, User};
use crate::support::plugins::widgets;

/// How many entries the recent changes table shows...
const RECENT: usize = 8;

/// The post counts on the cards; an author's count only their own posts, as their posts list does...
#[derive(Serialize)]
struct PostStats {
    published: u64,
    published_this_week: u64,
    drafts: u64,
    scheduled: u64,
    /// The next post the scheduler publishes and when, in the site's formats...
    next_scheduled: Option<(String, String)>,
}

#[derive(Serialize)]
struct MediaStats {
    files: u64,
    bytes: i64,
}

/// A post or page in the recent changes table...
#[derive(Serialize)]
struct Change {
    title: String,
    kind: &'static str,
    author: String,
    status: Status,
    updated_at: Timestamp,
    url: String,
}

/// What admins see about the site's safety; 2FA and the dependency check join it in stage 5...
#[derive(Serialize)]
struct Security {
    version: &'static str,
    admins: u64,
}

#[laravel::auth::page(home)]
pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<View> {
    let own = (!user.manages_content()).then_some(user.id);
    let settings = SiteSettings::load().await?;

    let stats = post_stats(own, &settings).await?;
    let media = MediaStats {
        files: Media::query().count().await?,
        bytes: Media::query()
            .sum::<Decimal>(Media::size)
            .await?
            .and_then(|total| total.to_i64())
            .unwrap_or(0),
    };
    let changes = recent_changes(&user, own).await?;
    let security = if user.is_admin() {
        Some(Security {
            version: env!("CARGO_PKG_VERSION"),
            admins: User::query().filter(User::role.eq(Role::Admin)).count().await?,
        })
    } else {
        None
    };

    let plugin_cards = widgets::cards(&user).await?;
    let local_time = settings.format_moment(laravel::now().timestamp())?;

    Ok(view(
        "admin.dashboard",
        data! { stats, media, changes, security, plugin_cards, local_time, mine_only => own.is_some() },
    ))
}

async fn post_stats(own: Option<u64>, settings: &SiteSettings) -> laravel::Result<PostStats> {
    let scope = || {
        Post::query()
            .filter(Post::not_trashed())
            .filter(own.map(|id| Post::author_id.eq(id)))
    };
    let week_ago = laravel::now() - 7.days();

    let next = scope()
        .filter(Post::status.eq(Status::Scheduled))
        .order_by(Post::published_at)
        .first()
        .await?;
    let next_scheduled = match next {
        Some(post) => match post.published_at {
            Some(at) => Some((post.title, settings.format_moment(at)?)),
            None => None,
        },
        None => None,
    };

    Ok(PostStats {
        published: scope().filter(Post::status.eq(Status::Published)).count().await?,
        published_this_week: scope()
            .filter(Post::status.eq(Status::Published) & Post::published_at.ge(week_ago))
            .count()
            .await?,
        drafts: scope().filter(Post::status.eq(Status::Draft)).count().await?,
        scheduled: scope().filter(Post::status.eq(Status::Scheduled)).count().await?,
        next_scheduled,
    })
}

/// The latest edited posts and, for roles that manage them, pages; the trash stays out...
async fn recent_changes(user: &User, own: Option<u64>) -> laravel::Result<Vec<Change>> {
    let mut changes = Vec::with_capacity(RECENT * 2);

    let recent_posts = Post::query()
        .filter(Post::not_trashed())
        .filter(own.map(|id| Post::author_id.eq(id)))
        .with(Post::author)
        .order_by(Post::updated_at.desc())
        .limit(RECENT as u64)
        .get()
        .await?;
    for post in recent_posts {
        changes.push(Change {
            url: route!(posts::edit, &post)?,
            author: post.author.name.clone(),
            title: post.title,
            kind: "Post",
            status: post.status,
            updated_at: post.updated_at,
        });
    }

    if user.can(PagePolicy::view_any, ()).await? {
        let recent_pages = Page::query()
            .filter(Page::not_trashed())
            .with(Page::author)
            .order_by(Page::updated_at.desc())
            .limit(RECENT as u64)
            .get()
            .await?;
        for page in recent_pages {
            changes.push(Change {
                url: route!(pages::edit, &page)?,
                author: page.author.name.clone(),
                title: page.title,
                kind: "Page",
                status: page.status,
                updated_at: page.updated_at,
            });
        }
    }

    changes.sort_by_key(|change| std::cmp::Reverse(change.updated_at));
    changes.truncate(RECENT);

    Ok(changes)
}
