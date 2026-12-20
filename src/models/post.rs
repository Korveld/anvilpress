use laravel::auth::policy;
use laravel::db::Condition;
use laravel::model::{BelongsTo, BelongsToMany, Changes, Draft, Faker, Hooks, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use crate::models::{Category, Media, Tag, User};
use crate::support::blocks::{self, Document};
use crate::support::markdown;

#[model(hooks)]
pub struct Post {
    pub id: u64,
    pub author_id: u64,
    pub title: String,
    pub slug: String,
    #[default]
    pub content: Document,
    #[default]
    pub excerpt: String,
    /// The content as plain text for full-text search (`support::search`), which can't read jsonb; the hooks below keep
    /// it current...
    #[default]
    pub search_text: String,
    #[default]
    pub status: Status,
    pub published_at: Option<Timestamp>,
    /// The cover image shown above the post and in link previews; deleting the file clears it...
    pub featured_media_id: Option<u64>,
    /// Set while the post is in the trash...
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub author: BelongsTo<User>,
    #[belongs_to(foreign_key = "featured_media_id")]
    pub featured_media: BelongsTo<Option<Media>>,
    #[belongs_to_many]
    pub categories: BelongsToMany<Category>,
    #[belongs_to_many]
    pub tags: BelongsToMany<Tag>,
}

impl Hooks for Post {
    async fn creating(post: &mut Draft<Self>) -> laravel::Result<()> {
        if let Some(content) = post.get(Post::content) {
            let text = blocks::to_plain_text(content);
            post.set(Post::search_text, text);
        }

        Ok(())
    }

    async fn updating(&mut self, changes: &Changes<Self>) -> laravel::Result<()> {
        if changes.has(Post::content) {
            self.search_text = blocks::to_plain_text(&self.content);
        }

        Ok(())
    }
}

/// Publication status shared by posts and pages; `Scheduled` waits for its `published_at`...
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Draft,
    Scheduled,
    Published,
}

impl Post {
    pub fn published() -> Condition {
        Post::status.eq(Status::Published) & Post::published_at.le(laravel::now()) & Post::not_trashed()
    }

    pub fn not_trashed() -> Condition {
        Post::deleted_at.is_null()
    }

    pub fn trashed() -> Condition {
        Post::deleted_at.is_not_null()
    }

    pub fn is_trashed(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// The excerpt, or the start of the content when there is none, as plain text for meta descriptions and lists...
    pub fn summary(&self) -> String {
        let text = if self.excerpt.trim().is_empty() {
            blocks::to_plain_text(&self.content)
        } else {
            markdown::to_plain_text(&self.excerpt)
        };

        shorten(text)
    }
}

/// Cuts text for a meta description or a list, at 160 characters...
pub(crate) fn shorten(text: String) -> String {
    match text.char_indices().nth(160) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text,
    }
}

pub struct PostPolicy;

#[policy]
impl PostPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }

    pub fn view(user: &User, post: &Post) -> bool {
        Self::may_edit(user, post)
    }

    pub fn create(_user: &User) -> bool {
        true
    }

    pub fn update(user: &User, post: &Post) -> bool {
        Self::may_edit(user, post)
    }

    pub fn publish(user: &User, post: &Post) -> bool {
        Self::may_edit(user, post)
    }

    pub fn delete(user: &User, post: &Post) -> bool {
        Self::may_edit(user, post)
    }
}

impl PostPolicy {
    fn may_edit(user: &User, post: &Post) -> bool {
        user.manages_content() || user.id == post.author_id
    }
}

#[factory(Post)]
pub struct PostFactory;

impl PostFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Post> {
        create!(Post {
            author: User::factory(),
            title: fake.sentence(),
            slug: fake.unique().slug(),
            content: blocks::from_markdown(&fake.paragraphs(3)),
        })
    }

    pub fn published(self) -> Self {
        self.state(|post, fake| post.status(Status::Published).published_at(fake.past(30.days())))
    }

    pub fn scheduled(self) -> Self {
        self.state(|post, fake| post.status(Status::Scheduled).published_at(fake.future(7.days())))
    }
}
