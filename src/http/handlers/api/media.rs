use laravel::auth::Authenticated;
use laravel::http::{Created, NoContent, UploadedFile};
use laravel::prelude::*;

use crate::actions;
use crate::http::handlers::admin::media::LibraryFile;
use crate::http::handlers::api::{self, File, List};
use crate::models::{Media, MediaFolder, MediaPolicy, User};

#[laravel::query]
pub struct MediaFilters {
    /// The files right in this folder...
    folder: Option<u64>,
    #[validate(max_length(100))]
    search: Option<String>,
    per_page: Option<u64>,
}

/// A file as `multipart/form-data`, checked as in the library...
#[laravel::input]
#[validate(authorize(MediaPolicy::create))]
pub struct StoreMedia {
    #[validate(bail, required, max_kilobytes(10240), LibraryFile)]
    file: UploadedFile,
    #[validate(exists(MediaFolder::id))]
    folder_id: Option<u64>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<MediaFilters>,
) -> laravel::Result<Json<List<File>>> {
    user.authorize(MediaPolicy::view_any, ()).await?;

    let files = Media::query()
        .filter(filters.folder.map(|id| Media::folder_id.eq(id)))
        .filter(filters.search.as_deref().map(|search| Media::filename.contains(search)))
        .order_by(Media::created_at.desc())
        .order_by(Media::id.desc())
        .paginate(api::per_page(filters.per_page, false))
        .await?;

    let mut entries = Vec::with_capacity(files.items().len());
    for media in files.items() {
        entries.push(File::of(media).await?);
    }

    Ok(Json(List::of(&files, entries)))
}

pub async fn show(Authenticated(user): Authenticated<User>, media: Media) -> laravel::Result<Json<File>> {
    user.authorize(MediaPolicy::view, &media).await?;

    Ok(Json(File::of(&media).await?))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<StoreMedia>,
) -> laravel::Result<Created<File>> {
    let folder = match form.folder_id {
        Some(id) => Some(MediaFolder::find_or_fail(id).await?),
        None => None,
    };
    let media = actions::media::store_upload(&user, folder.as_ref(), &form.file).await?;

    Ok(Created(File::of(&media).await?))
}

/// Deletes the file for good; files have no trash...
pub async fn destroy(Authenticated(user): Authenticated<User>, media: Media) -> laravel::Result<NoContent> {
    user.authorize(MediaPolicy::delete, &media).await?;

    actions::media::delete(media).await?;

    Ok(NoContent)
}
