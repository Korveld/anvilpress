use std::collections::HashSet;
use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use laravel::db;
use laravel::http::UploadedFile;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::storage;

use crate::jobs::GenerateMediaSizes;
use crate::models::{Media, MediaFolder, MediaSize, Page, Post, User};
use crate::support::{like, svg};

/// The longest name kept from an uploaded file or a new folder, before any `-1` suffix...
const MAX_NAME_LENGTH: usize = 100;

/// What the library takes by the type its bytes show; SVG, which is text, is checked on its own...
const DETECTED_TYPES: [&str; 5] = ["jpg", "png", "gif", "webp", "pdf"];

/// The longest side of an image the library takes, in pixels: above a 50-megapixel camera's...
pub const MAX_IMAGE_SIDE: u32 = 12_000;

/// The memory decoding one image may take. A small file can claim a huge picture (a decompression bomb); past this
/// the decoder gives up instead of taking the server's memory...
const MAX_DECODE_BYTES: u64 = 512 * 1024 * 1024;

/// An upload the library takes, as it will be kept.
pub enum Accepted {
    File {
        extension: &'static str,
        mime_type: &'static str,
        dimensions: Option<(i32, i32)>,
    },
    /// The SVG written anew from what is safe in it; the upload itself is never kept.
    Svg(svg::Cleaned),
}

/// Checks an upload by its contents, never its name: a type the library takes, an image whose size it can read and
/// that isn't too large, or an SVG that is a drawing once cleaned. The error says why not...
pub async fn inspect(file: &UploadedFile) -> Result<Accepted, &'static str> {
    if let (Some(extension), Some(mime_type)) = (file.extension(), file.content_type()) {
        let extension = DETECTED_TYPES
            .into_iter()
            .find(|accepted| *accepted == extension)
            .ok_or("must be a JPG, PNG, GIF, WebP, SVG or PDF file")?;
        let mime_type = known_mime_type(mime_type);
        if !mime_type.starts_with("image/") {
            return Ok(Accepted::File {
                extension,
                mime_type,
                dimensions: None,
            });
        }

        let path = file.path().to_owned();
        let dimensions = tokio::task::spawn_blocking(move || dimensions(&path))
            .await
            .ok()
            .flatten()
            .ok_or("is an image the library can't read")?;
        let side = u32::try_from(dimensions.0.max(dimensions.1)).unwrap_or(u32::MAX);
        if side > MAX_IMAGE_SIDE {
            return Err("is larger than 12000 pixels on a side");
        }

        return Ok(Accepted::File {
            extension,
            mime_type,
            dimensions: Some(dimensions),
        });
    }

    if !file
        .client_extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
    {
        return Err("must be a JPG, PNG, GIF, WebP, SVG or PDF file");
    }

    let bytes = file.bytes().await.map_err(|_| "can't be read")?;

    svg::sanitize(&bytes)
        .map(Accepted::Svg)
        .map_err(|_| "isn't an SVG drawing the library can clean")
}

/// The detected type as a constant, for the types `DETECTED_TYPES` lets through...
fn known_mime_type(detected: &str) -> &'static str {
    match detected {
        "image/jpeg" => "image/jpeg",
        "image/png" => "image/png",
        "image/gif" => "image/gif",
        "image/webp" => "image/webp",
        _ => "application/pdf",
    }
}

/// Makes a file or folder name safe for a path and an address while keeping it recognisable:
/// `Summer Party (1).JPG` keeps `Summer-Party-1`. Letters lose their accents, and anything but letters, digits,
/// `-` and `_` turns into a dash...
pub fn clean_name(raw: &str) -> String {
    let mut name = String::with_capacity(raw.len());

    for character in raw.ascii().chars() {
        if character.is_ascii_alphanumeric() || character == '_' {
            name.push(character);
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
    }

    let name = name.trim_end_matches('-');
    let end = name.len().min(MAX_NAME_LENGTH);

    name[..end].trim_end_matches('-').to_owned()
}

/// The uploaded file's own name without its extension, cleaned; the extension comes from the file's contents...
pub fn upload_stem(client_name: &str) -> String {
    let base = client_name.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = match base.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => base,
    };

    match clean_name(stem) {
        name if name.is_empty() => "file".to_owned(),
        name => name,
    }
}

/// `stem.extension`, or `stem-1.extension`, `stem-2.extension`, … when the folder already has a file by that name, as WordPress does...
pub async fn unique_filename(folder_id: Option<u64>, stem: &str, extension: &str) -> laravel::Result<String> {
    let mut candidate = format!("{stem}.{extension}");
    let mut suffix = 1;

    while filename_taken(folder_id, &candidate).await? {
        candidate = format!("{stem}-{suffix}.{extension}");
        suffix += 1;
    }

    Ok(candidate)
}

/// Whether the folder has a file by this name, ignoring case like the unique index does...
pub async fn filename_taken(folder_id: Option<u64>, filename: &str) -> laravel::Result<bool> {
    Media::query()
        .filter(Media::folder_id.eq(folder_id) & Media::filename.like(like::exactly(filename)))
        .exists()
        .await
}

pub async fn folder_name_taken(parent_id: Option<u64>, name: &str, except: Option<u64>) -> laravel::Result<bool> {
    MediaFolder::query()
        .filter(MediaFolder::parent_id.eq(parent_id) & MediaFolder::name.like(like::exactly(name)))
        .filter(except.map(|id| MediaFolder::id.ne(id)))
        .exists()
        .await
}

/// Every folder with its directory, sorted so subfolders follow their parent, for choosing where a file goes...
pub async fn folder_choices() -> laravel::Result<Vec<(u64, String)>> {
    let folders = MediaFolder::query().get().await?;
    let mut choices: Vec<(u64, String)> = folders
        .iter()
        .map(|folder| {
            let mut names = vec![folder.name.as_str()];
            let mut seen = HashSet::from([folder.id]);
            let mut next = folder.parent_id;

            while let Some(parent) = next.and_then(|id| folders.iter().find(|candidate| candidate.id == id)) {
                if !seen.insert(parent.id) {
                    break;
                }

                names.push(&parent.name);
                next = parent.parent_id;
            }

            names.reverse();

            (folder.id, names.join("/"))
        })
        .collect();

    choices.sort_by_key(|(_, path)| path.to_lowercase());

    Ok(choices)
}

/// How many posts and pages, trashed or not, mention an address under `/media/{prefix}` or one of its resized copies;
/// moving or renaming breaks them. Pass a folder's directory with a trailing `/`...
pub async fn content_linking_to(prefix: &str) -> laravel::Result<u64> {
    let escaped = like::exactly(prefix);
    let patterns: Vec<String> = std::iter::once(format!("%/media/{escaped}%"))
        .chain(
            MediaSize::ALL
                .iter()
                .map(|size| format!("%/media-sizes/{}/{escaped}%", size.name())),
        )
        .collect();

    // The addresses sit in the blocks' JSON (image URLs, links in text, classic Markdown); its text form keeps
    // slashes unescaped, so the patterns match it as they matched Markdown.
    let mentions = db::raw!("content::text LIKE ANY (ARRAY[{...patterns}])");

    let posts = Post::query().filter(mentions.clone());
    let pages = Page::query().filter(mentions);

    Ok(posts.count().await? + pages.count().await?)
}

/// The folder and its ancestors, from the root...
pub async fn ancestry(folder: &MediaFolder) -> laravel::Result<Vec<MediaFolder>> {
    let mut chain = vec![folder.clone()];
    let mut seen = HashSet::from([folder.id]);
    let mut next = folder.parent_id;

    while let Some(id) = next {
        if !seen.insert(id) {
            break;
        }

        let parent = MediaFolder::find_or_fail(id).await?;
        next = parent.parent_id;
        chain.push(parent);
    }

    chain.reverse();

    Ok(chain)
}

/// The folder's directory on the `media` disk, its ancestors' names joined; empty for the root...
pub async fn directory(folder: Option<&MediaFolder>) -> laravel::Result<String> {
    let Some(folder) = folder else {
        return Ok(String::new());
    };

    let names: Vec<String> = ancestry(folder).await?.into_iter().map(|folder| folder.name).collect();

    Ok(names.join("/"))
}

pub async fn create_folder(parent: Option<&MediaFolder>, name: &str) -> laravel::Result<MediaFolder> {
    let folder = create!(MediaFolder {
        parent_id: parent.map(|parent| parent.id),
        name: name,
    })
    .await?;

    storage::disk("media")?
        .make_directory(&directory(Some(&folder)).await?)
        .await?;

    Ok(folder)
}

/// Whether the folder holds no files and no folders, the only state in which it may go...
pub async fn folder_is_empty(folder: &MediaFolder) -> laravel::Result<bool> {
    let has_files = Media::query().filter(Media::folder_id.eq(folder.id)).exists().await?;
    let has_folders = MediaFolder::query()
        .filter(MediaFolder::parent_id.eq(folder.id))
        .exists()
        .await?;

    Ok(!has_files && !has_folders)
}

pub async fn delete_folder(folder: MediaFolder) -> laravel::Result<()> {
    let directory = directory(Some(&folder)).await?;

    folder.delete().await?;

    storage::disk("media")?.delete_directory(&directory).await?;

    let sizes = storage::disk("media-sizes")?;
    for size in MediaSize::ALL {
        sizes.delete_directory(&format!("{}/{directory}", size.name())).await?;
    }

    Ok(())
}

/// Keeps an upload under its own name in the folder, records it, and queues the resized copies. An SVG is kept as
/// cleaned, not as sent...
pub async fn store_upload(user: &User, folder: Option<&MediaFolder>, file: &UploadedFile) -> laravel::Result<Media> {
    let accepted = inspect(file)
        .await
        .map_err(|problem| laravel::Error::msg(format!("the upload {problem}")))?;
    let (extension, mime_type, dimensions) = match &accepted {
        Accepted::File {
            extension,
            mime_type,
            dimensions,
        } => (*extension, *mime_type, *dimensions),
        Accepted::Svg(cleaned) => ("svg", "image/svg+xml", cleaned.size),
    };
    let folder_id = folder.map(|folder| folder.id);
    let directory = directory(folder).await?;
    let filename = unique_filename(folder_id, &upload_stem(file.client_name()), extension).await?;

    let (path, size) = match accepted {
        Accepted::File { .. } => (file.store_as(&directory, &filename).disk("media").await?, file.size()),
        Accepted::Svg(cleaned) => {
            let path = if directory.is_empty() {
                filename.clone()
            } else {
                format!("{directory}/{filename}")
            };
            let size = cleaned.svg.len() as u64;
            storage::disk("media")?.put(&path, cleaned.svg).await?;
            (path, size)
        }
    };

    let media = create!(Media {
        folder_id: folder_id,
        author: user,
        filename: &filename,
        path: &path,
        mime_type: mime_type,
        size: i64::try_from(size).unwrap_or(i64::MAX),
        width: dimensions.map(|(width, _)| width),
        height: dimensions.map(|(_, height)| height),
    })
    .await;

    let media = match media {
        Ok(media) => media,
        Err(error) => {
            storage::disk("media")?.delete(&path).await?;
            return Err(error);
        }
    };

    if !media.is_resizable() {
        return Ok(media);
    }

    GenerateMediaSizes { media: media.clone() }.dispatch().await?;

    // A synchronous queue has made the copies by now; read the record again so the answer says so...
    Media::find_or_fail(media.id).await
}

/// Moves the file and its resized copies into another folder, keeping its name or adding `-1`, `-2`, … when the folder has one like it...
pub async fn move_to_folder(mut media: Media, folder: Option<&MediaFolder>) -> laravel::Result<Media> {
    let folder_id = folder.map(|folder| folder.id);
    let (stem, extension) = media.filename.rsplit_once('.').unwrap_or((&media.filename, "bin"));
    let filename = unique_filename(folder_id, stem, extension).await?;
    let directory = directory(folder).await?;
    let path = if directory.is_empty() {
        filename.clone()
    } else {
        format!("{directory}/{filename}")
    };

    let old_path = media.path.clone();
    let old_sizes: Vec<String> = MediaSize::ALL.iter().map(|size| media.size_path(*size)).collect();

    db::transaction(async |_| {
        update!(media {
            folder_id: folder_id,
            filename: &filename,
            path: &path,
        })
        .await?;

        storage::disk("media")?.move_to(&old_path, &path).await?;

        if media.has_sizes {
            let sizes = storage::disk("media-sizes")?;
            for (size, old) in MediaSize::ALL.iter().zip(&old_sizes) {
                if sizes.exists(old).await? {
                    sizes.move_to(old, &media.size_path(*size)).await?;
                }
            }
        }

        Ok(())
    })
    .await?;

    Ok(media)
}

/// Renames the folder's directory and rewrites the path of every file under it, subfolders included...
pub async fn rename_folder(mut folder: MediaFolder, name: &str) -> laravel::Result<MediaFolder> {
    let old_directory = directory(Some(&folder)).await?;
    let new_directory = match old_directory.rsplit_once('/') {
        Some((parent, _)) => format!("{parent}/{name}"),
        None => name.to_owned(),
    };

    if old_directory == new_directory {
        return Ok(folder);
    }

    let files = Media::query()
        .filter(Media::path.like(format!("{}/%", like::exactly(&old_directory))))
        .get()
        .await?;

    db::transaction(async |_| {
        update!(folder { name: name }).await?;

        for mut file in files {
            let path = format!("{new_directory}{}", &file.path[old_directory.len()..]);
            update!(file { path: &path }).await?;
        }

        rename_directory("media", &old_directory, &new_directory).await?;
        for size in MediaSize::ALL {
            let prefix = size.name();
            rename_directory(
                "media-sizes",
                &format!("{prefix}/{old_directory}"),
                &format!("{prefix}/{new_directory}"),
            )
            .await?;
        }

        Ok(())
    })
    .await?;

    Ok(folder)
}

/// Renames a directory on a local disk; one that was never created (a folder with no files yet) is skipped...
async fn rename_directory(disk: &str, from: &str, to: &str) -> laravel::Result<()> {
    let disk = storage::disk(disk)?;
    let (Some(from), Some(to)) = (disk.path(from)?, disk.path(to)?) else {
        return Err(laravel::Error::msg("media disks must be local"));
    };

    if tokio::fs::try_exists(&from).await? {
        tokio::fs::rename(&from, &to).await?;
    }

    Ok(())
}

/// Deletes the file, its resized copies and its record...
pub async fn delete(media: Media) -> laravel::Result<()> {
    storage::disk("media")?.delete(&media.path).await?;

    let sizes = storage::disk("media-sizes")?;
    for size in MediaSize::ALL {
        sizes.delete(&media.size_path(size)).await?;
    }

    media.delete().await?;

    Ok(())
}

/// Writes the resized copies of an image to the `media-sizes` disk, turned upright by its EXIF orientation...
pub async fn generate_sizes(mut media: Media) -> laravel::Result<Media> {
    let source = storage::disk("media")?
        .path(&media.path)?
        .ok_or_else(|| laravel::Error::msg("the media disk has no local path"))?;

    let sizes = storage::disk("media-sizes")?;
    let mut targets = Vec::new();

    for size in MediaSize::ALL {
        let path = media.size_path(size);

        if let Some((parent, _)) = path.rsplit_once('/') {
            sizes.make_directory(parent).await?;
        }

        let target = sizes
            .path(&path)?
            .ok_or_else(|| laravel::Error::msg("the media-sizes disk has no local path"))?;
        targets.push((size, target));
    }

    tokio::task::spawn_blocking(move || resize(&source, &targets)).await??;

    update!(media { has_sizes: true }).await?;

    Ok(media)
}

/// How far a decoder may go: no side longer than the library takes, and no more memory than `MAX_DECODE_BYTES`...
fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_SIDE);
    limits.max_image_height = Some(MAX_IMAGE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);

    limits
}

fn reader(path: &Path) -> image::ImageResult<ImageReader<std::io::BufReader<std::fs::File>>> {
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    reader.limits(limits());

    Ok(reader)
}

/// The image's size from its header alone, so it costs nothing whatever size the header claims...
fn dimensions(path: &Path) -> Option<(i32, i32)> {
    let (width, height) = ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;

    Some((i32::try_from(width).ok()?, i32::try_from(height).ok()?))
}

fn resize(source: &Path, targets: &[(MediaSize, PathBuf)]) -> image::ImageResult<()> {
    let mut decoder = reader(source)?.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);

    for (size, target) in targets {
        let bound = size.dimension();
        let resized = match size {
            MediaSize::Thumb => image.resize_to_fill(bound, bound, FilterType::Lanczos3),
            MediaSize::Medium if image.width() <= bound && image.height() <= bound => image.clone(),
            MediaSize::Medium => image.resize(bound, bound, FilterType::Lanczos3),
        };

        resized.save(target)?;
    }

    Ok(())
}
