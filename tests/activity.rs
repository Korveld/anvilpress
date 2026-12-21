use app::actions::{posts, publishing};
use app::models::{Activity, Category, Post, Role, Status, User};
use app::support::activity;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

/// The entries written since `after`, oldest first...
async fn entries_after(after: u64) -> laravel::Result<Vec<Activity>> {
    Activity::query()
        .filter(Activity::id.gt(after))
        .order_by(Activity::id)
        .get()
        .await
}

async fn last_id() -> laravel::Result<u64> {
    Ok(Activity::query()
        .order_by(Activity::id.desc())
        .first()
        .await?
        .map_or(0, |entry| entry.id))
}

fn actions(entries: &[Activity]) -> Vec<&str> {
    entries.iter().map(|entry| entry.action.as_str()).collect()
}

#[laravel::test]
async fn only_admins_read_the_log(app: Application) -> laravel::Result<()> {
    app.get("/admin/activity").await.assert_redirect_to("/admin/login");

    for user in [
        User::factory().editor().create().await?,
        User::factory().create().await?,
    ] {
        app.get("/admin/activity").acting_as(&user).await.assert_forbidden();
        app.get("/admin")
            .acting_as(&user)
            .await
            .assert_dont_see_html(r#"href="/admin/activity""#);
    }

    let admin = User::factory().admin().create().await?;
    app.get("/admin/activity")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_view_is("admin.activity.index")
        .assert_see_text("Created a user");

    Ok(())
}

#[laravel::test]
async fn a_post_s_life_is_logged_with_its_author_and_address(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let news = Category::factory().create().await?;
    let post = Post::factory()
        .state(|post, _| post.title("Hello").slug("hello"))
        .create()
        .await?;
    let start = last_id().await?;

    // Edits to the post's columns and to its categories in one save make one entry...
    app.put(format!("/admin/posts/{}", post.id))
        .acting_as(&editor)
        .with_ip([203, 0, 113, 9])
        .header("user-agent", "Test browser")
        .json(json!({
            "title": "Hello again",
            "slug": "hello",
            "content": post.content,
            "category_ids": [news.id],
        }))
        .await
        .assert_redirect();
    app.post(format!("/admin/posts/{}/publication", post.id))
        .acting_as(&editor)
        .form([("publish_at", "")])
        .await
        .assert_redirect();
    app.delete(format!("/admin/posts/{}", post.id))
        .acting_as(&editor)
        .await
        .assert_redirect();
    app.post(format!("/admin/posts/{}/restoration", post.id))
        .acting_as(&editor)
        .await
        .assert_redirect();

    let entries = entries_after(start).await?;
    assert_eq!(
        actions(&entries),
        ["post.updated", "post.published", "post.trashed", "post.restored"]
    );

    let edit = &entries[0];
    assert_eq!(edit.user_id, Some(editor.id));
    assert_eq!(edit.user_name.as_deref(), Some(editor.name.as_str()));
    assert_eq!(edit.subject_type.as_deref(), Some("post"));
    assert_eq!(edit.subject_id, Some(post.id));
    assert_eq!(edit.subject_label, "Hello again");
    assert_eq!(edit.details, json!({ "fields": ["categories", "title"] }));
    assert_eq!(edit.ip.map(|ip| ip.to_string()).as_deref(), Some("203.0.113.9"));
    assert_eq!(edit.user_agent.as_deref(), Some("Test browser"));

    Ok(())
}

#[laravel::test]
async fn saving_without_changes_logs_nothing(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let post = Post::factory()
        .state(|post, _| post.title("Same").slug("same"))
        .create()
        .await?;
    let start = last_id().await?;

    app.put(format!("/admin/posts/{}", post.id))
        .acting_as(&editor)
        .json(json!({ "title": "Same", "slug": "same", "content": post.content }))
        .await
        .assert_redirect();

    assert!(entries_after(start).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn sign_ins_are_logged_without_passwords(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { email: "jane@example.com", password: "correct-horse" }).await?;
    let start = last_id().await?;

    app.post("/admin/login")
        .form([("email", "jane@example.com"), ("password", "wrong-horse")])
        .await
        .assert_guest();
    app.post("/admin/login")
        .form([("email", "nobody@example.com"), ("password", "wrong-horse")])
        .await
        .assert_guest();
    let signed_in = app
        .post("/admin/login")
        .form([("email", "jane@example.com"), ("password", "correct-horse")])
        .await;
    signed_in.assert_redirect_to("/admin");
    app.post("/admin/logout")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect_to("/admin/login");

    let entries = entries_after(start).await?;
    assert_eq!(
        actions(&entries),
        ["login.failed", "login.failed", "login.succeeded", "logout"]
    );
    assert_eq!(entries[0].subject_id, Some(user.id));
    assert_eq!(entries[0].user_id, None);
    assert_eq!(entries[0].details, json!({ "login": "jane@example.com" }));
    assert_eq!(entries[1].subject_id, None);
    assert_eq!(entries[2].user_id, Some(user.id));
    assert_eq!(entries[3].user_id, Some(user.id));

    for entry in &entries {
        let details = entry.details.to_string();
        assert!(!details.contains("horse"), "{details}");
    }

    Ok(())
}

#[laravel::test]
async fn a_locked_account_s_attempts_are_logged(app: Application) {
    for n in 0..10 {
        app.post("/admin/login")
            .with_ip([203, 0, 113, n])
            .form([("email", "jane@example.com"), ("password", "wrong-horse")])
            .await;
    }

    app.post("/admin/login")
        .form([("email", "jane@example.com"), ("password", "wrong-horse")])
        .await
        .assert_invalid(&["email"]);

    let last = Activity::query()
        .order_by(Activity::id.desc())
        .first_or_fail()
        .await
        .unwrap();
    assert_eq!(last.action, "login.locked");
    assert_eq!(last.details, json!({ "login": "jane@example.com" }));
}

#[laravel::test]
async fn role_and_password_changes_are_logged_apart(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let author = User::factory().create().await?;
    let start = last_id().await?;

    app.put(format!("/admin/users/{}", author.id))
        .acting_as(&admin)
        .form([
            ("name", "Renamed"),
            ("email", author.email.as_str()),
            ("role", "editor"),
            ("password", "brand new pass"),
            ("password_confirmation", "brand new pass"),
        ])
        .await
        .assert_redirect();

    let entries = entries_after(start).await?;
    assert_eq!(
        actions(&entries),
        ["user.role_changed", "user.updated", "user.password_changed"]
    );
    assert_eq!(entries[0].details, json!({ "from": Role::Author, "to": Role::Editor }));
    assert_eq!(entries[1].details, json!({ "fields": ["name"] }));
    assert_eq!(entries[2].details, json!({}));
    assert!(entries.iter().all(|entry| entry.user_id == Some(admin.id)));

    Ok(())
}

#[laravel::test]
async fn settings_and_themes_are_logged(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let start = last_id().await?;

    app.put("/admin/settings")
        .acting_as(&admin)
        .form([
            ("name", "Renamed site"),
            ("description", ""),
            ("language", "en"),
            ("timezone", "UTC"),
            ("date_format", "%B %-d, %Y"),
            ("date_format_custom", ""),
            ("time_format", "%-I:%M %P"),
            ("time_format_custom", ""),
            ("week_starts_on", "1"),
        ])
        .await
        .assert_redirect();
    app.post("/admin/themes/plain/activation")
        .acting_as(&admin)
        .await
        .assert_redirect();
    app.delete("/admin/cached-pages")
        .acting_as(&admin)
        .await
        .assert_redirect();

    let entries = entries_after(start).await?;
    assert_eq!(
        actions(&entries),
        ["settings.updated", "theme.activated", "page_cache.cleared"]
    );
    assert_eq!(entries[0].details, json!({ "fields": ["name"] }));
    assert_eq!(entries[1].details, json!({ "from": "anvil", "to": "plain" }));

    Ok(())
}

#[laravel::test]
async fn the_system_publishes_and_empties_the_trash(app: Application) -> laravel::Result<()> {
    let scheduled = Post::factory()
        .state(|post, _| post.status(Status::Scheduled).published_at(laravel::now() + 1.hour()))
        .create()
        .await?;
    let trashed = Post::factory()
        .state(|post, _| post.deleted_at(laravel::now()))
        .create()
        .await?;
    let start = last_id().await?;

    app.travel(31.days());
    publishing::publish_due().await?;
    posts::empty_trash(posts::TRASH_DAYS).await?;

    let entries = entries_after(start).await?;
    assert_eq!(actions(&entries), ["post.published", "post.deleted"]);
    assert_eq!(entries[0].subject_id, Some(scheduled.id));
    assert_eq!(entries[1].subject_id, Some(trashed.id));
    assert!(entries.iter().all(|entry| entry.user_id.is_none()));

    Ok(())
}

#[laravel::test]
async fn the_log_page_names_subjects_and_filters(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let post = Post::factory().state(|post, _| post.title("Kept")).create().await?;
    let gone = Post::factory().state(|post, _| post.title("Gone")).create().await?;
    let gone_id = gone.id;
    gone.delete().await?;
    activity::record_as(&admin, "login.succeeded", None, json!({})).await?;

    app.get("/admin/activity")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_html(&format!(r#"/admin/posts/{}/edit""#, post.id))
        .assert_see_text("Deleted a post for good")
        .assert_see_text("Gone")
        .assert_dont_see_html(&format!(r#"/admin/posts/{gone_id}/edit""#));

    app.get("/admin/activity?area=sign_ins")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_text("Signed in")
        .assert_dont_see_text("Created a post");

    app.get(format!("/admin/activity?actor={}", admin.id))
        .acting_as(&admin)
        .await
        .assert_see_text("Signed in")
        .assert_dont_see_text("Created a post");

    app.get("/admin/activity?actor=system")
        .acting_as(&admin)
        .await
        .assert_see_text("Created a post")
        .assert_dont_see_text("Signed in");

    app.get("/admin/activity?from=2000-01-01&to=2000-01-31")
        .acting_as(&admin)
        .await
        .assert_see_text("No activity matches these filters.");

    app.get("/admin/activity?area=everything&actor=nobody")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_text("Created a post")
        .assert_see_text("Signed in");

    Ok(())
}

#[laravel::test]
async fn old_entries_are_pruned(app: Application) -> laravel::Result<()> {
    activity::record("settings.updated", None, json!({})).await?;

    app.travel((activity::KEEP_DAYS - 1).days());
    assert_eq!(activity::prune(activity::KEEP_DAYS).await?, 0);

    app.travel(2.days());
    assert_eq!(activity::prune(activity::KEEP_DAYS).await?, 1);

    Ok(())
}

#[laravel::test]
async fn the_unlock_command_lets_a_locked_account_in(app: Application) -> laravel::Result<()> {
    create!(User::factory() { email: "jane@example.com", password: "correct-horse" }).await?;

    app.command("user:unlock jane@example.com")
        .await
        .assert_successful()
        .assert_error_output_contains("jane@example.com isn't locked.");

    for n in 0..10 {
        app.post("/admin/login")
            .with_ip([203, 0, 113, n])
            .form([("email", "jane@example.com"), ("password", "wrong-horse")])
            .await;
    }

    app.command("user:unlock JANE@example.com")
        .await
        .assert_successful()
        .assert_error_output_contains("jane@example.com may sign in again.");

    app.post("/admin/login")
        .with_ip([198, 51, 100, 1])
        .form([("email", "jane@example.com"), ("password", "correct-horse")])
        .await
        .assert_redirect_to("/admin");

    assert!(
        Activity::query()
            .filter(Activity::action.eq("login.unlocked") & Activity::user_id.is_null())
            .exists()
            .await?
    );

    Ok(())
}
