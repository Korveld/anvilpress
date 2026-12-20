use std::io::Cursor;

use app::models::{Media, MediaFolder, Post, User};
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;

fn jpeg(name: &str, width: u32, height: u32) -> Attachment {
    let mut bytes = Vec::new();
    image::RgbImage::new(width, height)
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Jpeg)
        .expect("encode a JPEG");

    Attachment::from_data(bytes, name.to_owned())
}

#[laravel::test]
async fn guests_cannot_browse_the_library_as_json(app: Application) {
    app.get("/admin/media-library")
        .header("Accept", "application/json")
        .await
        .assert_status(401);
}

#[laravel::test]
async fn the_picker_browses_folders_and_searches(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let events = MediaFolder::factory()
        .state(|folder, _| folder.name("events"))
        .create()
        .await?;
    MediaFolder::factory()
        .for_(MediaFolder::parent, &events)
        .state(|folder, _| folder.name("2026"))
        .create()
        .await?;
    Media::factory()
        .for_(Media::folder, &events)
        .state(|media, _| media.filename("poster.jpg").path("events/poster.jpg"))
        .create()
        .await?;
    Media::factory()
        .state(|media, _| {
            media
                .filename("prices.pdf")
                .path("prices.pdf")
                .mime_type("application/pdf")
                .width(None::<i32>)
                .height(None::<i32>)
        })
        .create()
        .await?;

    app.get("/admin/media-library")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_json_path("folder", json!(null))
        .assert_json_path("folders.0.name", json!("events"))
        .assert_json_count_at("files", 1)
        .assert_json_path("files.0.filename", json!("prices.pdf"))
        .assert_json_path("files.0.is_image", json!(false))
        .assert_json_path("files.0.src", json!("/media/prices.pdf"))
        .assert_json_path("next_page", json!(null));

    app.get(format!("/admin/media-library?folder={}", events.id))
        .acting_as(&author)
        .await
        .assert_json_path("breadcrumbs.0.name", json!("events"))
        .assert_json_path("folders.0.name", json!("2026"))
        .assert_json_path("files.0.src", json!("/media/events/poster.jpg"));

    app.get("/admin/media-library?search=P&images=true")
        .acting_as(&author)
        .await
        .assert_json_count_at("folders", 0)
        .assert_json_count_at("files", 1)
        .assert_json_path("files.0.filename", json!("poster.jpg"));

    Ok(())
}

#[laravel::test]
async fn the_picker_pages_through_large_folders(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    Media::factory().count(31).create().await?;

    app.get("/admin/media-library")
        .acting_as(&author)
        .await
        .assert_json_count_at("files", 30)
        .assert_json_path("next_page", json!(2));
    app.get("/admin/media-library?page=2")
        .acting_as(&author)
        .await
        .assert_json_count_at("files", 1)
        .assert_json_path("next_page", json!(null));

    Ok(())
}

#[laravel::test]
async fn the_picker_uploads_and_offers_the_copy_that_fits_a_post(app: Application) -> laravel::Result<()> {
    let _media = storage::fake("media")?;
    let _sizes = storage::fake("media-sizes")?;
    let author = User::factory().create().await?;

    app.post("/admin/media-library")
        .acting_as(&author)
        .header("Accept", "application/json")
        .attach("files[]", jpeg("Wide shot.jpg", 2000, 1000))
        .attach("files[]", jpeg("Small.jpg", 300, 200))
        .await
        .assert_ok()
        .assert_json_count(2)
        .assert_json_path("0.filename", json!("Wide-shot.jpg"))
        .assert_json_path("0.src", json!("/media-sizes/medium/Wide-shot.jpg"))
        .assert_json_path("1.src", json!("/media/Small.jpg"))
        .assert_json_path_where("1.thumb_url", |url: String| {
            url.ends_with("/media-sizes/thumb/Small.jpg")
        });

    app.post("/admin/media-library")
        .acting_as(&author)
        .header("Accept", "application/json")
        .attach("files[]", Attachment::from_data(&b"not an image"[..], "fake.png"))
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test]
async fn the_editor_knows_the_library_and_the_featured_image(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let cover = Media::factory()
        .state(|media, _| media.filename("cover.jpg").path("cover.jpg"))
        .create()
        .await?;
    let post = Post::factory()
        .for_(Post::author, &author)
        .state(move |post, _| post.featured_media_id(cover.id))
        .create()
        .await?;

    app.get(format!("/admin/posts/{}/edit", post.id))
        .acting_as(&author)
        .await
        .assert_inertia()
        .equals("entry.featured_media.filename", json!("cover.jpg"))
        .equals("entry.featured_media.src", json!("/media/cover.jpg"))
        .satisfies("urls.media_library", |url: String| {
            url.ends_with("/admin/media-library")
        });

    let editor = User::factory().editor().create().await?;
    app.get("/admin/pages/create")
        .acting_as(&editor)
        .await
        .assert_inertia()
        .satisfies("urls.media_library", |url: String| {
            url.ends_with("/admin/media-library")
        });

    Ok(())
}

#[laravel::test]
async fn posts_take_an_image_as_their_featured_image(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let cover = Media::factory().create().await?;
    let pdf = Media::factory()
        .state(|media, _| media.filename("doc.pdf").path("doc.pdf").mime_type("application/pdf"))
        .create()
        .await?;
    let post = Post::factory().for_(Post::author, &author).create().await?;
    let cover_id = cover.id.to_string();
    let pdf_id = pdf.id.to_string();

    app.put(format!("/admin/posts/{}", post.id))
        .acting_as(&author)
        .form([("title", "With a cover"), ("featured_media_id", pdf_id.as_str())])
        .await
        .assert_invalid(&["featured_media_id"]);
    app.put(format!("/admin/posts/{}", post.id))
        .acting_as(&author)
        .form([("title", "With a cover"), ("featured_media_id", "999999")])
        .await
        .assert_invalid(&["featured_media_id"]);

    app.put(format!("/admin/posts/{}", post.id))
        .acting_as(&author)
        .form([("title", "With a cover"), ("featured_media_id", cover_id.as_str())])
        .await
        .assert_session_has("status", "Post saved.");
    assert_eq!(Post::find_or_fail(post.id).await?.featured_media_id, Some(cover.id));

    app.put(format!("/admin/posts/{}", post.id))
        .acting_as(&author)
        .form([("title", "Without a cover"), ("featured_media_id", "")])
        .await
        .assert_session_has("status", "Post saved.");
    assert_eq!(Post::find_or_fail(post.id).await?.featured_media_id, None);

    app.post("/admin/posts")
        .acting_as(&author)
        .form([("title", "New with a cover"), ("featured_media_id", cover_id.as_str())])
        .await
        .assert_redirect();
    let created = Post::query()
        .filter(Post::slug.eq("new-with-a-cover"))
        .first_or_fail()
        .await?;
    assert_eq!(created.featured_media_id, Some(cover.id));

    Ok(())
}

#[laravel::test]
async fn the_featured_image_shows_on_the_post_and_in_link_previews(app: Application) -> laravel::Result<()> {
    let cover = Media::factory()
        .state(|media, _| media.filename("cover.jpg").path("cover.jpg"))
        .create()
        .await?;
    Post::factory()
        .published()
        .state(move |post, _| post.title("Covered").slug("covered").featured_media_id(cover.id))
        .create()
        .await?;
    Post::factory()
        .published()
        .state(|post, _| post.slug("bare"))
        .create()
        .await?;

    app.get("/blog/covered")
        .await
        .assert_ok()
        .assert_see_html(r#"class="entry-cover""#)
        .assert_see_html(r#"<meta property="og:title" content="Covered – "#)
        .assert_see_html(r#"<meta property="og:image" content="http"#)
        .assert_see_html(r#"/media/cover.jpg">"#)
        .assert_see_html(r#"<meta name="twitter:card" content="summary_large_image">"#);

    app.get("/blog/bare")
        .await
        .assert_ok()
        .assert_see_html(r#"<meta property="og:type" content="article">"#)
        .assert_dont_see_html("og:image")
        .assert_dont_see_html("entry-cover");

    Ok(())
}

#[laravel::test]
async fn deleting_a_file_clears_it_as_a_featured_image(app: Application) -> laravel::Result<()> {
    let _media = storage::fake("media")?;
    let _sizes = storage::fake("media-sizes")?;
    let editor = User::factory().editor().create().await?;
    let cover = Media::factory().create().await?;
    let post = Post::factory()
        .state(move |post, _| post.featured_media_id(cover.id))
        .create()
        .await?;

    app.get(format!("/admin/media/{}", cover.id))
        .acting_as(&editor)
        .await
        .assert_see_text("It's the featured image of 1 post, which will have none.");

    app.delete(format!("/admin/media/{}", cover.id))
        .acting_as(&editor)
        .await
        .assert_session_has("status", "File deleted.");

    assert_eq!(Post::find_or_fail(post.id).await?.featured_media_id, None);
    app.assert_model_exists(&post).await;

    Ok(())
}
