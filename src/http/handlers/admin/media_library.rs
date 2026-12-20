use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde::Serialize;

use crate::actions;
use crate::http::handlers::admin::media::StoreMedia;
use crate::models::{Media, MediaFolder, MediaPolicy, MediaSize, User};
use crate::support::files::site_relative;

/// The media library as JSON for the content editor's picker; the admin's own library page is `media::index`...
#[laravel::query]
pub struct LibraryFilters {
    folder: Option<u64>,
    #[validate(max_length(100))]
    search: Option<String>,
    /// Only images, for choosing a featured image...
    #[default]
    images: bool,
    #[default = 1]
    page: u64,
}

#[derive(Serialize)]
pub struct Library {
    folder: Option<FolderEntry>,
    breadcrumbs: Vec<FolderEntry>,
    folders: Vec<FolderEntry>,
    files: Vec<FileEntry>,
    next_page: Option<u64>,
}

#[derive(Serialize)]
pub struct FolderEntry {
    id: u64,
    name: String,
}

/// A file as the editor uses it: `src` is what goes into Markdown, an address without the site's origin...
#[derive(Serialize)]
pub struct FileEntry {
    id: u64,
    filename: String,
    path: String,
    mime_type: String,
    is_image: bool,
    width: Option<i32>,
    height: Option<i32>,
    thumb_url: String,
    src: String,
}

const PER_PAGE: u64 = 30;

pub async fn index(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Library>> {
    user.authorize(MediaPolicy::view_any, ()).await?;

    let filters: LibraryFilters = request.query().await?;
    let folder = match filters.folder {
        Some(id) => Some(MediaFolder::find_or_fail(id).await?),
        None => None,
    };
    let folder_id = folder.as_ref().map(|folder| folder.id);

    let breadcrumbs = match &folder {
        Some(folder) => actions::media::ancestry(folder).await?,
        None => Vec::new(),
    };
    let folders = if filters.search.is_some() {
        Vec::new()
    } else {
        MediaFolder::query()
            .filter(MediaFolder::parent_id.eq(folder_id))
            .order_by(MediaFolder::name)
            .get()
            .await?
    };

    let files = Media::query()
        .filter(match filters.search.as_deref() {
            Some(search) => Media::filename.contains(search),
            None => Media::folder_id.eq(folder_id),
        })
        .filter(filters.images.then(|| Media::mime_type.like("image/%")))
        .order_by(Media::created_at.desc())
        .order_by(Media::id.desc())
        .offset((filters.page.max(1) - 1) * PER_PAGE)
        .limit(PER_PAGE + 1)
        .get()
        .await?;

    let next_page = (files.len() as u64 > PER_PAGE).then_some(filters.page.max(1) + 1);
    let mut entries = Vec::with_capacity(files.len());
    for media in files.into_iter().take(PER_PAGE as usize) {
        entries.push(file_entry(media).await?);
    }

    Ok(Json(Library {
        folder: folder.map(folder_entry),
        breadcrumbs: breadcrumbs.into_iter().map(folder_entry).collect(),
        folders: folders.into_iter().map(folder_entry).collect(),
        files: entries,
        next_page,
    }))
}

/// Uploads from the editor's picker; the same rules as the library page, answered with the new files...
pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<StoreMedia>,
) -> laravel::Result<Json<Vec<FileEntry>>> {
    let folder = match form.folder_id {
        Some(id) => Some(MediaFolder::find_or_fail(id).await?),
        None => None,
    };

    let mut entries = Vec::with_capacity(form.files.len());
    for file in &form.files {
        let media = actions::media::store_upload(&user, folder.as_ref(), file).await?;
        entries.push(file_entry(media).await?);
    }

    Ok(Json(entries))
}

pub async fn file_entry(media: Media) -> laravel::Result<FileEntry> {
    let thumb_url = media.size_url(MediaSize::Thumb).await?;
    let src = site_relative(&media.insert_url().await?).to_owned();

    Ok(FileEntry {
        id: media.id,
        is_image: media.is_image(),
        thumb_url,
        src,
        filename: media.filename,
        path: media.path,
        mime_type: media.mime_type,
        width: media.width,
        height: media.height,
    })
}

fn folder_entry(folder: MediaFolder) -> FolderEntry {
    FolderEntry {
        id: folder.id,
        name: folder.name,
    }
}
