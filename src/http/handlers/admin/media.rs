use std::collections::HashMap;

use laravel::auth::Authenticated;
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::validation::{Field, Message, RuleError, ValidationRule};
use laravel::view::View;
use serde::Serialize;

use crate::actions;
use crate::models::{Media, MediaFolder, MediaFolderPolicy, MediaPolicy, MediaSize, Post, User};

/// The largest file the library takes, in kilobytes; `routes::web` lets a form carry twenty of them...
pub const MAX_UPLOAD_KILOBYTES: u64 = 10 * 1024;

#[laravel::query]
#[derive(Serialize)]
pub struct MediaFilters {
    folder: Option<u64>,
    #[validate(max_length(100))]
    search: Option<String>,
}

#[laravel::input]
#[validate(authorize(MediaPolicy::create))]
pub struct StoreMedia {
    #[validate(bail, min_items(1), max_items(20), max_kilobytes(10240), LibraryFile)]
    pub files: Vec<UploadedFile>,
    #[validate(exists(MediaFolder::id))]
    pub folder_id: Option<u64>,
}

/// Each file is one the library takes (`actions::media::inspect`): a JPG, PNG, GIF, WebP or PDF by its contents, not
/// its name, an image of a size it can handle, or an SVG it can clean...
pub struct LibraryFile;

impl ValidationRule for LibraryFile {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let Some(value) = field.value else {
            return Ok(());
        };
        let items = value.as_array().unwrap_or(std::slice::from_ref(value));

        for item in items {
            let Some(file) = item.as_file() else {
                return Err(field.reject("The :attribute must be files."));
            };
            if let Err(problem) = actions::media::inspect(file).await {
                return Err(field.reject(Message::new(format!("“:file” {problem}.")).with("file", file.client_name())));
            }
        }

        Ok(())
    }
}

#[laravel::input]
#[validate(authorize(MediaPolicy::update, route))]
pub struct MoveMedia {
    #[validate(exists(MediaFolder::id))]
    folder_id: Option<u64>,
}

/// A file in the library grid, with the addresses the view shows it by...
#[derive(Serialize)]
struct Tile {
    media: Media,
    url: String,
    thumb_url: String,
}

/// Lists a folder's subfolders and files; a search looks through every folder, and htmx searches get only the results block...
pub async fn index(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<View> {
    user.authorize(MediaPolicy::view_any, ()).await?;

    let filters: MediaFilters = request.query().await?;
    let folder = match filters.folder {
        Some(id) => Some(MediaFolder::find_or_fail(id).await?),
        None => None,
    };
    let folder_id = folder.as_ref().map(|folder| folder.id);
    let searching = filters.search.is_some();

    let breadcrumbs = match &folder {
        Some(folder) => actions::media::ancestry(folder).await?,
        None => Vec::new(),
    };

    let folders = if searching {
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
        .order_by(Media::created_at.desc())
        .order_by(Media::id.desc())
        .paginate(40)
        .await?
        .appends(&filters);

    let mut urls = HashMap::new();
    for media in files.items() {
        urls.insert(media.id, (media.url().await?, media.size_url(MediaSize::Thumb).await?));
    }
    let files = files.map(|media| {
        let (url, thumb_url) = urls.remove(&media.id).unwrap_or_default();
        Tile { media, url, thumb_url }
    });

    let can_manage_folders = user.can(MediaFolderPolicy::create, ()).await?;
    let can_rename_folder = match &folder {
        Some(folder) => user.can(MediaFolderPolicy::update, folder).await?,
        None => false,
    };
    let can_delete_folder = match &folder {
        Some(folder) => {
            user.can(MediaFolderPolicy::delete, folder).await? && actions::media::folder_is_empty(folder).await?
        }
        None => false,
    };
    let directory = actions::media::directory(folder.as_ref()).await?;
    let linking_posts = if can_rename_folder {
        actions::media::content_linking_to(&format!("{directory}/")).await?
    } else {
        0
    };
    let max_upload_megabytes = MAX_UPLOAD_KILOBYTES / 1024;

    let partial = request.header("hx-target") == Some("results");

    Ok(view(
        "admin.media.index",
        data! {
            folder,
            breadcrumbs,
            directory,
            folders,
            files,
            filters,
            can_manage_folders,
            can_rename_folder,
            can_delete_folder,
            linking_posts,
            max_upload_megabytes,
        },
    )
    .fragment_if(partial, "results"))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<StoreMedia>,
) -> laravel::Result<Redirect> {
    let folder = match form.folder_id {
        Some(id) => Some(MediaFolder::find_or_fail(id).await?),
        None => None,
    };

    for file in &form.files {
        actions::media::store_upload(&user, folder.as_ref(), file).await?;
    }

    let status = match form.files.len() {
        1 => "File uploaded.".to_owned(),
        count => format!("{count} files uploaded."),
    };

    Ok(Redirect::to(folder_url(form.folder_id)?).with("status", status))
}

pub async fn show(Authenticated(user): Authenticated<User>, media: Media) -> laravel::Result<View> {
    user.authorize(MediaPolicy::view, &media).await?;

    let file_url = media.url().await?;
    let preview_url = media.size_url(MediaSize::Medium).await?;
    let author = User::find_or_fail(media.author_id).await?.name;
    let breadcrumbs = match media.folder_id {
        Some(id) => actions::media::ancestry(&MediaFolder::find_or_fail(id).await?).await?,
        None => Vec::new(),
    };
    let can_delete = user.can(MediaPolicy::delete, &media).await?;
    let can_move = user.can(MediaPolicy::update, &media).await?;
    let folders: Vec<(String, String)> = if can_move {
        std::iter::once((String::new(), "Media (top level)".to_owned()))
            .chain(
                actions::media::folder_choices()
                    .await?
                    .into_iter()
                    .map(|(id, path)| (id.to_string(), path)),
            )
            .collect()
    } else {
        Vec::new()
    };
    let linking_posts = actions::media::content_linking_to(&media.path).await?;
    let featured_in = Post::query()
        .filter(Post::featured_media_id.eq(media.id))
        .count()
        .await?;

    Ok(view(
        "admin.media.show",
        data! { media, file_url, preview_url, author, breadcrumbs, can_delete, can_move, folders, linking_posts, featured_in },
    ))
}

/// Moves the file into another folder, which changes its address; the file's page warns about links in posts first...
pub async fn update(media: Media, Valid(form): Valid<MoveMedia>) -> laravel::Result<Redirect> {
    if media.folder_id == form.folder_id {
        return Ok(redirect!(show, &media).with("error", "The file is already in this folder."));
    }

    let folder = match form.folder_id {
        Some(id) => Some(MediaFolder::find_or_fail(id).await?),
        None => None,
    };

    let media = actions::media::move_to_folder(media, folder.as_ref()).await?;

    Ok(redirect!(show, &media).with("status", format!("File moved to /media/{}.", media.path)))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, media: Media) -> laravel::Result<Redirect> {
    user.authorize(MediaPolicy::delete, &media).await?;

    let folder_id = media.folder_id;

    actions::media::delete(media).await?;

    Ok(Redirect::to(folder_url(folder_id)?).with("status", "File deleted."))
}

/// The library's address showing the folder, or the root...
pub fn folder_url(folder_id: Option<u64>) -> laravel::Result<String> {
    let index = route!(index)?;

    Ok(match folder_id {
        Some(id) => format!("{index}?folder={id}"),
        None => index,
    })
}
