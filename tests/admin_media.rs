use std::io::Cursor;

use app::actions::media::{clean_name, upload_stem};
use app::models::{Media, MediaFolder, Page, Post, User};
use app::support::blocks;
use laravel::http::client::Attachment;
use laravel::storage::{self, FakeDisk};
use laravel::testing::prelude::*;

struct Disks {
    media: FakeDisk,
    sizes: FakeDisk,
}

fn fake_disks() -> laravel::Result<Disks> {
    Ok(Disks {
        media: storage::fake("media")?,
        sizes: storage::fake("media-sizes")?,
    })
}

fn encoded(name: &str, width: u32, height: u32, format: image::ImageFormat) -> Attachment {
    let mut bytes = Vec::new();
    image::RgbImage::new(width, height)
        .write_to(&mut Cursor::new(&mut bytes), format)
        .expect("encode the image");

    Attachment::from_data(bytes, name.to_owned())
}

fn jpeg(name: &str, width: u32, height: u32) -> Attachment {
    encoded(name, width, height, image::ImageFormat::Jpeg)
}

fn pdf(name: &str) -> Attachment {
    Attachment::from_data(
        &b"%PDF-1.4\n1 0 obj << >> endobj\ntrailer << >>\n%%EOF\n"[..],
        name.to_owned(),
    )
}

async fn filenames(folder_id: Option<u64>) -> laravel::Result<Vec<String>> {
    Ok(Media::query()
        .filter(Media::folder_id.eq(folder_id))
        .order_by(Media::id)
        .get()
        .await?
        .into_iter()
        .map(|media| media.filename)
        .collect())
}

#[test]
fn names_stay_recognisable_but_safe() {
    assert_eq!(clean_name("Summer Party (1)"), "Summer-Party-1");
    assert_eq!(clean_name("Café Crème_2026"), "Cafe-Creme_2026");
    assert_eq!(clean_name("../../etc/passwd"), "etc-passwd");
    assert_eq!(clean_name("!!!"), "");
    assert_eq!(upload_stem("C:\\Users\\me\\IMG_0042.JPG"), "IMG_0042");
    assert_eq!(upload_stem("archive.tar.gz"), "archive-tar");
    assert_eq!(upload_stem(".png"), "png");
    assert_eq!(upload_stem("???.png"), "file");
}

#[laravel::test]
async fn guests_cannot_reach_the_library(app: Application) {
    app.get("/admin/media").await.assert_redirect_to("/admin/login");
    app.post("/admin/media").await.assert_redirect_to("/admin/login");
}

#[laravel::test]
async fn every_role_opens_the_library(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;

    app.get("/admin/media")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_view_is("admin.media.index")
        .assert_see_text("Nothing here yet. Upload files or drop them on this page.")
        .assert_see_text("Upload files")
        .assert_dont_see_text("New folder")
        .assert_see_html(r#"aria-current="page""#);

    Ok(())
}

#[laravel::test]
async fn uploads_keep_their_names_with_a_suffix_when_taken(app: Application) -> laravel::Result<()> {
    let disks = fake_disks()?;
    let author = User::factory().create().await?;

    app.post("/admin/media")
        .acting_as(&author)
        .attach("files[]", Attachment::fake_image("Summer Party.png", 640, 480))
        .attach("files[]", Attachment::fake_image("Summer Party.PNG", 10, 10))
        .await
        .assert_redirect_to("/admin/media")
        .assert_session_has("status", "2 files uploaded.");
    app.post("/admin/media")
        .acting_as(&author)
        .attach("files[]", Attachment::fake_image("summer-party.png", 10, 10))
        .await
        .assert_session_has("status", "File uploaded.");

    assert_eq!(
        filenames(None).await?,
        ["Summer-Party.png", "Summer-Party-1.png", "summer-party-2.png"]
    );

    let media = Media::query()
        .filter(Media::filename.eq("Summer-Party.png"))
        .first_or_fail()
        .await?;
    assert_eq!(media.path, "Summer-Party.png");
    assert_eq!(media.mime_type, "image/png");
    assert_eq!((media.width, media.height), (Some(640), Some(480)));
    assert_eq!(media.author_id, author.id);
    disks.media.assert_exists("Summer-Party.png").await;
    disks.media.assert_exists("summer-party-2.png").await;

    Ok(())
}

#[laravel::test]
async fn images_get_resized_copies_and_pdfs_do_not(app: Application) -> laravel::Result<()> {
    let disks = fake_disks()?;
    let author = User::factory().create().await?;

    app.post("/admin/media")
        .acting_as(&author)
        .attach("files[]", jpeg("Beach.jpeg", 2000, 1000))
        .attach("files[]", pdf("Price list.pdf"))
        .await
        .assert_session_has("status", "2 files uploaded.");

    let photo = Media::query()
        .filter(Media::filename.eq("Beach.jpg"))
        .first_or_fail()
        .await?;
    assert!(photo.has_sizes);
    disks.sizes.assert_exists("thumb/Beach.jpg").await;
    disks.sizes.assert_exists("medium/Beach.jpg").await;

    let thumb = image::open(
        storage::disk("media-sizes")?
            .path("thumb/Beach.jpg")?
            .expect("local path"),
    )
    .expect("open the thumbnail");
    assert_eq!((thumb.width(), thumb.height()), (400, 400));
    let medium = image::open(
        storage::disk("media-sizes")?
            .path("medium/Beach.jpg")?
            .expect("local path"),
    )
    .expect("open the medium copy");
    assert_eq!((medium.width(), medium.height()), (1024, 512));

    let price_list = Media::query()
        .filter(Media::filename.eq("Price-list.pdf"))
        .first_or_fail()
        .await?;
    assert_eq!(price_list.mime_type, "application/pdf");
    assert!(!price_list.has_sizes);
    assert_eq!(price_list.width, None);
    disks.media.assert_exists("Price-list.pdf").await;

    Ok(())
}

#[laravel::test]
async fn the_type_comes_from_the_contents_not_the_name(app: Application) -> laravel::Result<()> {
    let disks = fake_disks()?;
    let author = User::factory().create().await?;

    for attachment in [
        Attachment::from_data(&b"<?php echo 'hi';"[..], "innocent.png"),
        Attachment::from_data(
            &br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#[..],
            "logo.svg",
        ),
        Attachment::fake("empty.pdf", 10),
    ] {
        app.post("/admin/media")
            .acting_as(&author)
            .attach("files[]", attachment)
            .await
            .assert_invalid(&["files"]);
    }

    app.post("/admin/media")
        .acting_as(&author)
        .attach("files[]", encoded("disguised.pdf", 20, 20, image::ImageFormat::Png))
        .await
        .assert_valid(&["files"]);

    assert_eq!(filenames(None).await?, ["disguised.png"]);
    disks.media.assert_missing("innocent.png").await;

    Ok(())
}

#[laravel::test]
async fn the_site_serves_uploads_as_their_type(app: Application) -> laravel::Result<()> {
    let _disks = fake_disks()?;
    let author = User::factory().create().await?;

    app.post("/admin/media")
        .acting_as(&author)
        .attach("files[]", Attachment::fake_image("Logo.png", 32, 32))
        .await
        .assert_redirect();

    app.get("/media/Logo.png")
        .await
        .assert_ok()
        .assert_header("content-type", "image/png")
        .assert_header("x-content-type-options", "nosniff");
    app.get("/media-sizes/thumb/Logo.png").await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn folders_are_directories_in_the_address(app: Application) -> laravel::Result<()> {
    let disks = fake_disks()?;
    let editor = User::factory().editor().create().await?;

    app.post("/admin/media-folders")
        .acting_as(&editor)
        .form([("name", "Summer Events!")])
        .await
        .assert_session_has("status", "Folder “Summer-Events” created.");
    let events = MediaFolder::query()
        .filter(MediaFolder::name.eq("Summer-Events"))
        .first_or_fail()
        .await?;

    let events_id = events.id.to_string();
    app.post("/admin/media-folders")
        .acting_as(&editor)
        .form([("name", "2026"), ("parent_id", events_id.as_str())])
        .await
        .assert_redirect();
    let year = MediaFolder::query()
        .filter(MediaFolder::name.eq("2026"))
        .first_or_fail()
        .await?;
    assert_eq!(year.parent_id, Some(events.id));

    let year_id = year.id.to_string();
    app.post("/admin/media")
        .acting_as(&editor)
        .form([("folder_id", year_id.as_str())])
        .attach("files[]", Attachment::fake_image("photo.png", 50, 50))
        .await
        .assert_redirect_to(format!("/admin/media?folder={}", year.id));
    app.post("/admin/media")
        .acting_as(&editor)
        .attach("files[]", Attachment::fake_image("photo.png", 50, 50))
        .await
        .assert_redirect_to("/admin/media");

    let photo = Media::query()
        .filter(Media::folder_id.eq(year.id))
        .first_or_fail()
        .await?;
    assert_eq!(photo.filename, "photo.png");
    assert_eq!(photo.path, "Summer-Events/2026/photo.png");
    disks.media.assert_exists("Summer-Events/2026/photo.png").await;
    disks.sizes.assert_exists("thumb/Summer-Events/2026/photo.png").await;
    assert_eq!(filenames(None).await?, ["photo.png"]);

    app.get(format!("/admin/media?folder={}", events.id))
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_see_text_in_order(&["Media", "Summer-Events"])
        .assert_see_text("2026")
        .assert_see_text("/media/Summer-Events/…");
    app.get(format!("/admin/media?folder={}", year.id))
        .acting_as(&editor)
        .await
        .assert_see_text("photo.png")
        .assert_see_text("50×50");

    Ok(())
}

#[laravel::test]
async fn folder_names_must_be_free_and_meaningful(app: Application) -> laravel::Result<()> {
    let _disks = fake_disks()?;
    let editor = User::factory().editor().create().await?;
    MediaFolder::factory()
        .state(|folder, _| folder.name("Events"))
        .create()
        .await?;

    app.post("/admin/media-folders")
        .acting_as(&editor)
        .form([("name", "events")])
        .await
        .assert_invalid(&["name"]);
    app.post("/admin/media-folders")
        .acting_as(&editor)
        .form([("name", "???")])
        .await
        .assert_invalid(&["name"]);
    app.post("/admin/media-folders")
        .acting_as(&editor)
        .form([("name", "Events"), ("parent_id", "999999")])
        .await
        .assert_invalid(&["parent_id"]);

    assert_eq!(MediaFolder::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn only_empty_folders_can_be_deleted(app: Application) -> laravel::Result<()> {
    let disks = fake_disks()?;
    let editor = User::factory().editor().create().await?;
    let events = MediaFolder::factory()
        .state(|folder, _| folder.name("events"))
        .create()
        .await?;
    let year = MediaFolder::factory()
        .for_(MediaFolder::parent, &events)
        .state(|folder, _| folder.name("2026"))
        .create()
        .await?;
    let file = Media::factory()
        .for_(Media::folder, &year)
        .state(|media, _| media.filename("a.jpg").path("events/2026/a.jpg"))
        .create()
        .await?;

    for folder in [&events, &year] {
        app.delete(format!("/admin/media-folders/{}", folder.id))
            .acting_as(&editor)
            .await
            .assert_redirect_to(format!("/admin/media?folder={}", folder.id))
            .assert_session_has(
                "error",
                "Only an empty folder can be deleted. Move or delete what's in it first.",
            );
    }

    file.delete().await?;
    app.delete(format!("/admin/media-folders/{}", year.id))
        .acting_as(&editor)
        .await
        .assert_redirect_to(format!("/admin/media?folder={}", events.id))
        .assert_session_has("status", "Folder deleted.");

    app.assert_model_missing(&year).await;
    app.assert_model_exists(&events).await;
    disks.media.assert_missing("events/2026").await;

    Ok(())
}

#[laravel::test]
async fn authors_upload_but_do_not_manage_folders(app: Application) -> laravel::Result<()> {
    let _disks = fake_disks()?;
    let author = User::factory().create().await?;
    let folder = MediaFolder::factory().create().await?;

    app.post("/admin/media-folders")
        .acting_as(&author)
        .form([("name", "mine")])
        .await
        .assert_forbidden();
    app.delete(format!("/admin/media-folders/{}", folder.id))
        .acting_as(&author)
        .await
        .assert_forbidden();

    app.assert_model_exists(&folder).await;
    assert_eq!(MediaFolder::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn authors_delete_only_their_own_files(app: Application) -> laravel::Result<()> {
    let disks = fake_disks()?;
    let author = User::factory().create().await?;
    let editor = User::factory().editor().create().await?;

    app.post("/admin/media")
        .acting_as(&author)
        .attach("files[]", Attachment::fake_image("mine.png", 20, 20))
        .await
        .assert_redirect();
    app.post("/admin/media")
        .acting_as(&editor)
        .attach("files[]", Attachment::fake_image("theirs.png", 20, 20))
        .await
        .assert_redirect();
    let mine = Media::query()
        .filter(Media::filename.eq("mine.png"))
        .first_or_fail()
        .await?;
    let theirs = Media::query()
        .filter(Media::filename.eq("theirs.png"))
        .first_or_fail()
        .await?;

    app.get(format!("/admin/media/{}", theirs.id))
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_dont_see_text("Delete file");
    app.delete(format!("/admin/media/{}", theirs.id))
        .acting_as(&author)
        .await
        .assert_forbidden();

    app.delete(format!("/admin/media/{}", mine.id))
        .acting_as(&author)
        .await
        .assert_redirect_to("/admin/media")
        .assert_session_has("status", "File deleted.");
    app.assert_model_missing(&mine).await;
    disks.media.assert_missing("mine.png").await;
    disks.sizes.assert_missing("thumb/mine.png").await;
    disks.sizes.assert_missing("medium/mine.png").await;

    app.delete(format!("/admin/media/{}", theirs.id))
        .acting_as(&editor)
        .await
        .assert_redirect();
    app.assert_model_missing(&theirs).await;

    Ok(())
}

#[laravel::test]
async fn a_file_shows_its_details(app: Application) -> laravel::Result<()> {
    let _disks = fake_disks()?;
    let editor = User::factory().editor().create().await?;

    app.post("/admin/media")
        .acting_as(&editor)
        .attach("files[]", jpeg("Team photo.jpg", 300, 200))
        .await
        .assert_redirect();
    let photo = Media::query().first_or_fail().await?;

    app.get(format!("/admin/media/{}", photo.id))
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_view_is("admin.media.show")
        .assert_see_text("Team-photo.jpg")
        .assert_see_text("image/jpeg")
        .assert_see_text("300 × 200 px")
        .assert_see_html("/media/Team-photo.jpg")
        .assert_see_html("/media-sizes/medium/Team-photo.jpg")
        .assert_see_text("Delete file");

    Ok(())
}

#[laravel::test]
async fn search_looks_through_every_folder(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let events = MediaFolder::factory()
        .state(|folder, _| folder.name("events"))
        .create()
        .await?;
    Media::factory()
        .for_(Media::folder, &events)
        .state(|media, _| media.filename("Concert.jpg").path("events/Concert.jpg"))
        .create()
        .await?;
    Media::factory()
        .state(|media, _| media.filename("logo.png").path("logo.png").mime_type("image/png"))
        .create()
        .await?;

    app.get("/admin/media?search=CONCERT")
        .acting_as(&editor)
        .header("HX-Request", "true")
        .header("HX-Target", "results")
        .await
        .assert_ok()
        .assert_see_text("Concert.jpg")
        .assert_see_text("/media/events/Concert.jpg")
        .assert_dont_see_text("logo.png")
        .assert_dont_see_html("<html");

    app.get("/admin/media?search=nothing")
        .acting_as(&editor)
        .await
        .assert_see_text("No files match this search.");

    Ok(())
}

async fn upload(app: &Application, user: &User, folder: Option<&MediaFolder>, attachment: Attachment) -> Media {
    let folder_id = folder.map(|folder| folder.id.to_string()).unwrap_or_default();

    app.post("/admin/media")
        .acting_as(user)
        .form([("folder_id", folder_id.as_str())])
        .attach("files[]", attachment)
        .await
        .assert_redirect();

    Media::query()
        .order_by(Media::id.desc())
        .first_or_fail()
        .await
        .expect("the upload is recorded")
}

#[laravel::test]
async fn moving_a_file_keeps_its_name_unless_the_folder_has_one(app: Application) -> laravel::Result<()> {
    let disks = fake_disks()?;
    let editor = User::factory().editor().create().await?;
    let events = MediaFolder::factory()
        .state(|folder, _| folder.name("events"))
        .create()
        .await?;
    upload(
        &app,
        &editor,
        Some(&events),
        Attachment::fake_image("photo.png", 20, 20),
    )
    .await;
    let photo = upload(&app, &editor, None, Attachment::fake_image("photo.png", 20, 20)).await;

    app.put(format!("/admin/media/{}", photo.id))
        .acting_as(&editor)
        .form([("folder_id", events.id.to_string().as_str())])
        .await
        .assert_redirect_to(format!("/admin/media/{}", photo.id))
        .assert_session_has("status", "File moved to /media/events/photo-1.png.");

    let photo = Media::find_or_fail(photo.id).await?;
    assert_eq!(photo.folder_id, Some(events.id));
    assert_eq!(photo.filename, "photo-1.png");
    assert_eq!(photo.path, "events/photo-1.png");
    disks.media.assert_missing("photo.png").await;
    disks.media.assert_exists("events/photo-1.png").await;
    disks.media.assert_exists("events/photo.png").await;
    disks.sizes.assert_missing("thumb/photo.png").await;
    disks.sizes.assert_exists("thumb/events/photo-1.png").await;
    disks.sizes.assert_exists("medium/events/photo-1.png").await;

    app.put(format!("/admin/media/{}", photo.id))
        .acting_as(&editor)
        .form([("folder_id", events.id.to_string().as_str())])
        .await
        .assert_session_has("error", "The file is already in this folder.");

    app.put(format!("/admin/media/{}", photo.id))
        .acting_as(&editor)
        .form([("folder_id", "")])
        .await
        .assert_session_has("status", "File moved to /media/photo-1.png.");
    disks.media.assert_exists("photo-1.png").await;

    Ok(())
}

#[laravel::test]
async fn authors_move_only_their_own_files(app: Application) -> laravel::Result<()> {
    let _disks = fake_disks()?;
    let author = User::factory().create().await?;
    let editor = User::factory().editor().create().await?;
    let folder = MediaFolder::factory().create().await?;
    let mine = upload(&app, &author, None, Attachment::fake_image("mine.png", 20, 20)).await;
    let theirs = upload(&app, &editor, None, Attachment::fake_image("theirs.png", 20, 20)).await;
    let folder_id = folder.id.to_string();

    app.get(format!("/admin/media/{}", theirs.id))
        .acting_as(&author)
        .await
        .assert_dont_see_text("Move to folder");
    app.put(format!("/admin/media/{}", theirs.id))
        .acting_as(&author)
        .form([("folder_id", folder_id.as_str())])
        .await
        .assert_forbidden();
    assert_eq!(Media::find_or_fail(theirs.id).await?.folder_id, None);

    app.put(format!("/admin/media/{}", mine.id))
        .acting_as(&author)
        .form([("folder_id", folder_id.as_str())])
        .await
        .assert_session_has("status", format!("File moved to /media/{}/mine.png.", folder.name));

    Ok(())
}

#[laravel::test]
async fn the_file_page_warns_about_posts_that_show_it(app: Application) -> laravel::Result<()> {
    let _disks = fake_disks()?;
    let editor = User::factory().editor().create().await?;
    let photo = upload(&app, &editor, None, Attachment::fake_image("photo.png", 20, 20)).await;

    app.get(format!("/admin/media/{}", photo.id))
        .acting_as(&editor)
        .await
        .assert_see_text("Move to folder")
        .assert_see_text("Moving changes the file's address.")
        .assert_see_text("No posts or pages show this file right now.");

    Post::factory()
        .state(|post, _| {
            post.content(blocks::from_markdown(
                "![Sunset](http://localhost/media-sizes/medium/photo.png)",
            ))
        })
        .create()
        .await?;
    Page::factory()
        .state(|page, _| page.content(blocks::from_markdown("[Download](/media/photo.png)")))
        .create()
        .await?;
    Post::factory()
        .state(|post, _| {
            post.content(blocks::from_markdown(
                "![Other](/media/photo.png.bak) ![Elsewhere](/media/events/photo.png)",
            ))
        })
        .create()
        .await?;

    app.get(format!("/admin/media/{}", photo.id))
        .acting_as(&editor)
        .await
        .assert_see_text("3 posts and pages show this file. Their images and links will break until you update them.");

    Ok(())
}

#[laravel::test]
async fn renaming_a_folder_moves_everything_under_it(app: Application) -> laravel::Result<()> {
    let disks = fake_disks()?;
    let editor = User::factory().editor().create().await?;
    let events = MediaFolder::factory()
        .state(|folder, _| folder.name("events"))
        .create()
        .await?;
    let year = MediaFolder::factory()
        .for_(MediaFolder::parent, &events)
        .state(|folder, _| folder.name("2026"))
        .create()
        .await?;
    let poster = upload(
        &app,
        &editor,
        Some(&events),
        Attachment::fake_image("poster.png", 20, 20),
    )
    .await;
    let photo = upload(&app, &editor, Some(&year), Attachment::fake_image("photo.png", 20, 20)).await;
    let outside = upload(&app, &editor, None, Attachment::fake_image("events-flyer.png", 20, 20)).await;

    Post::factory()
        .state(|post, _| post.content(blocks::from_markdown("![Poster](/media/events/poster.png)")))
        .create()
        .await?;
    Post::factory()
        .state(|post, _| post.content(blocks::from_markdown("![Flyer](/media/events-flyer.png)")))
        .create()
        .await?;

    app.get(format!("/admin/media?folder={}", events.id))
        .acting_as(&editor)
        .await
        .assert_see_text("Rename this folder")
        .assert_see_text("1 post or page links to files here.");

    app.put(format!("/admin/media-folders/{}", events.id))
        .acting_as(&editor)
        .form([("new_name", "Festivals!")])
        .await
        .assert_redirect_to(format!("/admin/media?folder={}", events.id))
        .assert_session_has("status", "Folder renamed to “Festivals”.");

    assert_eq!(MediaFolder::find_or_fail(events.id).await?.name, "Festivals");
    assert_eq!(Media::find_or_fail(poster.id).await?.path, "Festivals/poster.png");
    assert_eq!(Media::find_or_fail(photo.id).await?.path, "Festivals/2026/photo.png");
    assert_eq!(Media::find_or_fail(outside.id).await?.path, "events-flyer.png");
    disks.media.assert_exists("Festivals/poster.png").await;
    disks.media.assert_exists("Festivals/2026/photo.png").await;
    disks.media.assert_missing("events/poster.png").await;
    disks.media.assert_exists("events-flyer.png").await;
    disks.sizes.assert_exists("thumb/Festivals/2026/photo.png").await;
    disks.sizes.assert_missing("thumb/events/2026/photo.png").await;

    app.get("/media/Festivals/2026/photo.png").await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn folder_renames_must_be_free_and_are_for_editors(app: Application) -> laravel::Result<()> {
    let _disks = fake_disks()?;
    let editor = User::factory().editor().create().await?;
    let author = User::factory().create().await?;
    let events = MediaFolder::factory()
        .state(|folder, _| folder.name("events"))
        .create()
        .await?;
    MediaFolder::factory()
        .state(|folder, _| folder.name("Archive"))
        .create()
        .await?;

    app.put(format!("/admin/media-folders/{}", events.id))
        .acting_as(&editor)
        .form([("new_name", "archive")])
        .await
        .assert_invalid(&["new_name"]);
    app.put(format!("/admin/media-folders/{}", events.id))
        .acting_as(&author)
        .form([("new_name", "Mine")])
        .await
        .assert_forbidden();
    assert_eq!(MediaFolder::find_or_fail(events.id).await?.name, "events");

    app.put(format!("/admin/media-folders/{}", events.id))
        .acting_as(&editor)
        .form([("new_name", "Events")])
        .await
        .assert_session_has("status", "Folder renamed to “Events”.");
    assert_eq!(MediaFolder::find_or_fail(events.id).await?.name, "Events");

    Ok(())
}
