use app::models::{Post, SiteSettings, User};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

async fn save_settings(name: &str, description: &str, language: &str, timezone: &str) -> laravel::Result<()> {
    SiteSettings {
        name: name.to_owned(),
        description: description.to_owned(),
        language: language.to_owned(),
        timezone: timezone.to_owned(),
        date_format: "%B %-d, %Y".to_owned(),
        time_format: "%-I:%M %P".to_owned(),
        week_starts_on: 1,
        ..SiteSettings::load().await?
    }
    .save()
    .await
}

/// A valid settings form, with `changes` replacing or adding fields...
fn form<'a>(changes: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut fields = vec![
        ("name", "Site"),
        ("description", ""),
        ("language", "en"),
        ("timezone", "UTC"),
        ("date_format", "%B %-d, %Y"),
        ("date_format_custom", ""),
        ("time_format", "%-I:%M %P"),
        ("time_format_custom", ""),
        ("week_starts_on", "1"),
    ];

    for (key, value) in changes {
        match fields.iter_mut().find(|(field, _)| field == key) {
            Some(field) => field.1 = value,
            None => fields.push((key, value)),
        }
    }

    fields
}

#[laravel::test]
async fn guests_cannot_reach_the_settings(app: Application) {
    app.get("/admin/settings").await.assert_redirect_to("/admin/login");
}

#[laravel::test]
async fn only_admins_change_the_settings(app: Application) -> laravel::Result<()> {
    for user in [
        User::factory().editor().create().await?,
        User::factory().create().await?,
    ] {
        app.get("/admin/settings").acting_as(&user).await.assert_forbidden();
        app.put("/admin/settings")
            .acting_as(&user)
            .form(form(&[("name", "Taken over")]))
            .await
            .assert_forbidden();
        app.get("/admin")
            .acting_as(&user)
            .await
            .assert_dont_see_html(r#"/admin/settings""#);
    }

    assert_ne!(SiteSettings::load().await?.name, "Taken over");

    Ok(())
}

#[laravel::test]
async fn settings_start_from_the_defaults(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let settings = SiteSettings::load().await?;

    assert_eq!(settings.name, laravel::config().app.name);
    assert_eq!(settings.description, "");
    assert_eq!(settings.language, "en");
    assert_eq!(settings.timezone, "UTC");
    assert_eq!(settings.date_format, "%B %-d, %Y");
    assert_eq!(settings.time_format, "%-I:%M %P");
    assert_eq!(settings.week_starts_on, 1);

    app.get("/admin/settings")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_view_is("admin.settings.edit")
        .assert_see_text("Site name")
        .assert_see_html(r#"value="Europe/Berlin""#)
        .assert_see_html(r#"value="America/New_York""#)
        .assert_see_text("America/New York")
        .assert_see_html(r#"<option value="UTC" selected>"#)
        .assert_see_html(r#"/admin/settings""#);

    Ok(())
}

#[laravel::test]
async fn admins_save_the_settings(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.put("/admin/settings")
        .acting_as(&admin)
        .form(form(&[
            ("name", "  Forge Notes "),
            ("description", "Notes from the forge."),
            ("language", "ru"),
            ("timezone", "Europe/Moscow"),
            ("date_format", "%d.%m.%Y"),
            ("time_format", "custom"),
            ("time_format_custom", "%H.%M"),
            ("week_starts_on", "0"),
        ]))
        .await
        .assert_redirect_to("/admin/settings")
        .assert_session_has("status", "Settings saved.");

    let settings = SiteSettings::load().await?;
    assert_eq!(settings.name, "Forge Notes");
    assert_eq!(settings.description, "Notes from the forge.");
    assert_eq!(settings.language, "ru");
    assert_eq!(settings.timezone, "Europe/Moscow");
    assert_eq!(settings.date_format, "%d.%m.%Y");
    assert_eq!(settings.time_format, "%H.%M");
    assert_eq!(settings.week_starts_on, 0);

    app.get("/admin/settings")
        .acting_as(&admin)
        .await
        .assert_see_html(r#"<title>Settings · Forge Notes admin</title>"#)
        .assert_see_html(r#"<option value="Europe/Moscow" selected"#)
        .assert_see_html(r#"value="%d.%m.%Y" checked"#)
        .assert_see_html(r#"value="custom" x-ref="custom" checked"#)
        .assert_see_html(r#"value="%H.%M""#)
        .assert_see_html(r#"<option value="0" selected>Sunday</option>"#);

    app.put("/admin/settings")
        .acting_as(&admin)
        .form(form(&[
            ("name", "Renamed"),
            ("language", "ru"),
            ("timezone", "Europe/Moscow"),
        ]))
        .await
        .assert_valid(&["name", "date_format_custom", "time_format_custom", "week_starts_on"])
        .assert_redirect();
    let settings = SiteSettings::load().await?;
    assert_eq!(settings.name, "Renamed");
    assert_eq!(settings.description, "");
    assert_eq!(settings.date_format, "%B %-d, %Y");

    Ok(())
}

#[laravel::test]
async fn settings_must_be_known_values(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.put("/admin/settings")
        .acting_as(&admin)
        .form(form(&[("name", "")]))
        .await
        .assert_invalid(&["name"]);
    app.put("/admin/settings")
        .acting_as(&admin)
        .form(form(&[("language", "klingon")]))
        .await
        .assert_invalid(&["language"]);
    app.put("/admin/settings")
        .acting_as(&admin)
        .form(form(&[("timezone", "Mars/Olympus_Mons")]))
        .await
        .assert_invalid(&["timezone"]);
    app.put("/admin/settings")
        .acting_as(&admin)
        .form(form(&[("date_format", "custom"), ("date_format_custom", "%d %")]))
        .await
        .assert_invalid(&["date_format_custom"]);
    app.put("/admin/settings")
        .acting_as(&admin)
        .form(form(&[("time_format", "custom"), ("time_format_custom", "")]))
        .await
        .assert_invalid(&["time_format_custom"]);
    app.put("/admin/settings")
        .acting_as(&admin)
        .form(form(&[("week_starts_on", "7")]))
        .await
        .assert_invalid(&["week_starts_on"]);

    assert_eq!(SiteSettings::load().await?.name, laravel::config().app.name);

    Ok(())
}

#[laravel::test]
async fn the_site_uses_its_name_language_and_description(app: Application) -> laravel::Result<()> {
    save_settings("Forge Notes", "Notes from the forge.", "de", "UTC").await?;
    Post::factory()
        .published()
        .state(|post, _| post.slug("hello"))
        .create()
        .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see_html(r#"<html lang="de">"#)
        .assert_see_html("<title>Forge Notes – Notes from the forge.</title>")
        .assert_see_html(r#"<meta name="description" content="Notes from the forge.">"#)
        .assert_see_text("Notes from the forge.");
    app.get("/blog/hello")
        .await
        .assert_see_html(r#"<meta property="og:site_name" content="Forge Notes">"#);
    app.get("/admin/login")
        .await
        .assert_see_html("· Forge Notes admin</title>");

    Ok(())
}

#[laravel::test]
async fn dates_on_the_site_follow_the_time_zone(app: Application) -> laravel::Result<()> {
    let late: Timestamp = "2026-12-01T22:30:00Z".parse().expect("a timestamp");
    Post::factory()
        .published()
        .state(move |post, _| post.slug("late-night").published_at(late))
        .create()
        .await?;

    app.get("/blog/late-night").await.assert_see_text("December 1, 2026");

    save_settings("Site", "", "en", "Asia/Tokyo").await?;

    app.get("/blog/late-night")
        .await
        .assert_see_text("December 2, 2026")
        .assert_dont_see_text("December 1, 2026");
    app.get("/").await.assert_see_text("December 2, 2026");

    let mut settings = SiteSettings::load().await?;
    settings.date_format = "%d/%m/%Y".to_owned();
    settings.save().await?;

    app.get("/blog/late-night").await.assert_see_text("02/12/2026");
    app.get("/").await.assert_see_text("02/12/2026");

    Ok(())
}

#[laravel::test]
async fn publication_times_are_read_in_the_time_zone(app: Application) -> laravel::Result<()> {
    save_settings("Site", "", "en", "Europe/Berlin").await?;
    let author = User::factory().create().await?;
    let post = Post::factory().for_(Post::author, &author).create().await?;

    app.get(format!("/admin/posts/{}/edit", post.id))
        .acting_as(&author)
        .await
        .assert_inertia()
        .equals("timezone", json!("Europe/Berlin"))
        .equals("name", json!("Site"));

    app.post(format!("/admin/posts/{}/publication", post.id))
        .acting_as(&author)
        .form([("publish_at", "2030-01-15T10:00")])
        .await
        .assert_session_has("status", "Post scheduled.");

    let expected: Timestamp = "2030-01-15T09:00:00Z".parse().expect("a timestamp");
    assert_eq!(Post::find_or_fail(post.id).await?.published_at, Some(expected));

    app.get(format!("/admin/posts/{}/edit", post.id))
        .acting_as(&author)
        .await
        .assert_inertia()
        .equals("entry.published_label", json!("January 15, 2030 at 10:00 am"));

    Ok(())
}

#[laravel::test]
async fn format_previews_follow_the_choice(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let today = laravel::now().strftime("%Y").to_string();

    app.get("/admin/settings?date_format=custom&date_format_custom=%25Y")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "date-preview")
        .await
        .assert_ok()
        .assert_see_text(&today)
        .assert_dont_see_html("<html");
    app.get("/admin/settings?time_format=custom&time_format_custom=%25H%25")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "time-preview")
        .await
        .assert_see_text("That format has an unknown directive.");

    Ok(())
}

#[laravel::test]
async fn the_settings_page_explains_the_time_zone(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.get("/admin/settings")
        .acting_as(&admin)
        .await
        .assert_see_text("Universal time is")
        .assert_see_text("This time zone doesn't observe daylight saving time.");

    save_settings("Site", "", "en", "Europe/Berlin").await?;

    app.get("/admin/settings")
        .acting_as(&admin)
        .await
        .assert_see_text("Local time is")
        .assert_see_text("Daylight saving time");

    Ok(())
}
