use laravel::auth::policy;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::storage;
use laravel::time::Timestamp;

use crate::models::User;

/// An uploaded file; `path` is where it lives on the `media` disk and its address under `/media`...
#[model(table = "media")]
pub struct Media {
    pub id: u64,
    pub folder_id: Option<u64>,
    pub author_id: u64,
    pub filename: String,
    pub path: String,
    pub mime_type: String,
    pub size: i64,
    pub width: Option<i32>,
    pub height: Option<i32>,
    /// Set once the queued job has made the resized copies on the `media-sizes` disk...
    #[default]
    pub has_sizes: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub folder: BelongsTo<Option<MediaFolder>>,
    #[belongs_to]
    pub author: BelongsTo<User>,
}

/// A directory in the media library; its name is the directory's name on disk and in the files' addresses...
#[model]
pub struct MediaFolder {
    pub id: u64,
    pub parent_id: Option<u64>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub parent: BelongsTo<Option<MediaFolder>>,
    #[has_many(foreign_key = "parent_id")]
    pub children: HasMany<MediaFolder>,
    #[has_many(foreign_key = "folder_id")]
    pub files: HasMany<Media>,
}

/// The resized copies the queue makes of each image, named by the directory they live in on the `media-sizes` disk...
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaSize {
    /// A square crop for the library grid...
    Thumb,
    /// Fits within 1024×1024 for posts...
    Medium,
}

impl MediaSize {
    pub const ALL: [MediaSize; 2] = [MediaSize::Thumb, MediaSize::Medium];

    pub fn name(self) -> &'static str {
        match self {
            MediaSize::Thumb => "thumb",
            MediaSize::Medium => "medium",
        }
    }

    pub fn dimension(self) -> u32 {
        match self {
            MediaSize::Thumb => 400,
            MediaSize::Medium => 1024,
        }
    }
}

impl Media {
    pub async fn url(&self) -> laravel::Result<String> {
        storage::disk("media")?.url(&self.path).await
    }

    /// The resized copy's address, or the original's until the copies exist or when there are none (PDFs, GIFs)...
    pub async fn size_url(&self, size: MediaSize) -> laravel::Result<String> {
        if self.has_sizes {
            storage::disk("media-sizes")?.url(&self.size_path(size)).await
        } else {
            self.url().await
        }
    }

    /// What a post shows: the medium copy when the original is larger than it, otherwise the original. A fresh
    /// upload's copy is still being made by the queue, so its address is given before the file exists...
    pub async fn insert_url(&self) -> laravel::Result<String> {
        let bound = i32::try_from(MediaSize::Medium.dimension()).unwrap_or(i32::MAX);
        let larger = self.width.is_some_and(|width| width > bound) || self.height.is_some_and(|height| height > bound);

        if self.is_resizable() && larger {
            storage::disk("media-sizes")?
                .url(&self.size_path(MediaSize::Medium))
                .await
        } else {
            self.url().await
        }
    }

    pub fn size_path(&self, size: MediaSize) -> String {
        format!("{}/{}", size.name(), self.path)
    }

    pub fn is_image(&self) -> bool {
        self.mime_type.starts_with("image/")
    }

    /// Whether the queue makes resized copies; GIFs stay as they are so animations keep playing, and SVGs are drawn
    /// at any size...
    pub fn is_resizable(&self) -> bool {
        self.is_image() && !matches!(self.mime_type.as_str(), "image/gif" | "image/svg+xml")
    }
}

pub struct MediaPolicy;

/// Every role uploads files for its posts; authors move and delete only their own, as in WordPress...
#[policy]
impl MediaPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }

    pub fn view(_user: &User, _media: &Media) -> bool {
        true
    }

    pub fn create(_user: &User) -> bool {
        true
    }

    pub fn update(user: &User, media: &Media) -> bool {
        user.manages_content() || user.id == media.author_id
    }

    pub fn delete(user: &User, media: &Media) -> bool {
        user.manages_content() || user.id == media.author_id
    }
}

pub struct MediaFolderPolicy;

/// Folders are part of every file's address under them, so only admins and editors create, rename or remove them...
#[policy]
impl MediaFolderPolicy {
    pub fn create(user: &User) -> bool {
        user.manages_content()
    }

    pub fn update(user: &User, _folder: &MediaFolder) -> bool {
        user.manages_content()
    }

    pub fn delete(user: &User, _folder: &MediaFolder) -> bool {
        user.manages_content()
    }
}

#[factory(Media)]
pub struct MediaFactory;

impl MediaFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Media> {
        let filename = format!("{}.jpg", fake.unique().slug());

        create!(Media {
            author: User::factory(),
            path: &filename,
            filename: &filename,
            mime_type: "image/jpeg",
            size: 1024,
            width: 800,
            height: 600,
        })
    }
}

#[factory(MediaFolder)]
pub struct MediaFolderFactory;

impl MediaFolderFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<MediaFolder> {
        create!(MediaFolder {
            name: fake.unique().slug()
        })
    }
}
