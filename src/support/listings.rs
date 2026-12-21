//! What the public site's lists of posts show: one card per post with its cover, date, excerpt and categories, a
//! page at a time.

use laravel::db::Condition;
use laravel::head;
use laravel::pagination::Paginator;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::models::{Category, Media, MediaSize, Post, SiteSettings};
use crate::support::{hooks, seo};

/// A cover image: the post's featured image when it is an image...
#[derive(Debug, Serialize)]
pub struct Featured {
    pub url: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct PostCard {
    pub title: String,
    pub slug: String,
    pub published_at: Option<Timestamp>,
    pub summary: String,
    pub featured: Option<Featured>,
    pub categories: Vec<Category>,
}

impl Featured {
    /// The cover a list shows: the medium copy, which is plenty for a card...
    pub async fn card(media: &Media) -> laravel::Result<Option<Self>> {
        Self::of(media, media.size_url(MediaSize::Medium).await?)
    }

    /// The cover above a post and in its link previews...
    pub async fn full(media: &Media) -> laravel::Result<Option<Self>> {
        Self::of(media, media.insert_url().await?)
    }

    fn of(media: &Media, url: String) -> laravel::Result<Option<Self>> {
        Ok(media.is_image().then_some(Self {
            url,
            width: media.width,
            height: media.height,
        }))
    }
}

/// One page of a list of posts: the cards and the links to the other pages...
#[derive(Debug, Serialize)]
pub struct Feed {
    pub posts: Vec<PostCard>,
    pub pagination: Pagination,
    /// How many posts the whole list holds, across its pages...
    pub total: u64,
}

/// The pages of a list for a theme's pagination: numbered links with gaps, and the previous and next pages. The
/// first page's address has no `?page=1`, so each page has one address...
#[derive(Debug, Serialize)]
pub struct Pagination {
    pub current: u64,
    pub last: u64,
    pub previous: Option<String>,
    pub next: Option<String>,
    pub pages: Vec<PageLink>,
}

/// A numbered page, or a gap between numbers when `number` is none...
#[derive(Debug, Serialize)]
pub struct PageLink {
    pub number: Option<u64>,
    pub url: Option<String>,
    pub is_current: bool,
}

impl Pagination {
    pub fn of<T>(paginator: &Paginator<T>) -> Self {
        let (current, last) = (paginator.current_page(), paginator.last_page());
        let url = |page: u64| page_url(paginator, page);

        let mut numbers: Vec<u64> = [1, current.saturating_sub(1), current, current + 1, last]
            .into_iter()
            .filter(|page| (1..=last).contains(page))
            .collect();
        numbers.sort_unstable();
        numbers.dedup();

        let mut pages = Vec::with_capacity(numbers.len() * 2);
        for (index, page) in numbers.iter().enumerate() {
            if index > 0 && page - numbers[index - 1] > 1 {
                pages.push(PageLink {
                    number: None,
                    url: None,
                    is_current: false,
                });
            }
            pages.push(PageLink {
                number: Some(*page),
                url: Some(url(*page)),
                is_current: *page == current,
            });
        }

        Self {
            current,
            last,
            previous: (current > 1).then(|| url(current - 1)),
            next: (current < last).then(|| url(current + 1)),
            pages,
        }
    }
}

/// The paginator adds the page last, so the first page loses its `page=1` and keeps the rest of the query...
fn page_url<T>(paginator: &Paginator<T>, page: u64) -> String {
    let url = paginator.url(page);
    if page > 1 {
        return url;
    }

    url.strip_suffix("?page=1")
        .or_else(|| url.strip_suffix("&page=1"))
        .map_or_else(|| url.clone(), str::to_owned)
}

/// The published posts, newest first, a page at a time...
pub async fn latest() -> laravel::Result<Feed> {
    feed(Post::published()).await
}

/// The published posts that also match `condition`, such as being in a category...
pub async fn latest_where(condition: Condition) -> laravel::Result<Feed> {
    feed(Post::published() & condition).await
}

async fn feed(filter: Condition) -> laravel::Result<Feed> {
    let per_page = SiteSettings::current().await?.posts_per_page;
    let posts = Post::query()
        .filter(filter)
        .with((Post::featured_media, Post::categories))
        .order_by(Post::published_at.desc())
        .order_by(Post::id.desc())
        .paginate(per_page)
        .await?;

    Feed::of(posts).await
}

impl Feed {
    /// The cards of a page of posts loaded with their featured media and categories; a page past the last one, as
    /// `?page=` may ask for, isn't found...
    pub async fn of(posts: Paginator<Post>) -> laravel::Result<Self> {
        let posts = posts.with_query_string();
        if posts.current_page() > posts.last_page() {
            laravel::abort!(404);
        }

        let pagination = Pagination::of(&posts);
        head::merge(seo::paged(&pagination));
        let total = posts.total();
        let mut cards = Vec::with_capacity(posts.items().len());
        for post in posts.into_items() {
            let featured = match &*post.featured_media {
                Some(media) => Featured::card(media).await?,
                None => None,
            };
            cards.push(PostCard {
                summary: hooks::excerpt(&post).await?,
                featured,
                categories: post.categories.to_vec(),
                title: post.title,
                slug: post.slug,
                published_at: post.published_at,
            });
        }

        Ok(Self {
            posts: cards,
            pagination,
            total,
        })
    }
}
