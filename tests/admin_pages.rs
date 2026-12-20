use app::models::{Page, Status, User};
use app::support::blocks;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

async fn page_titled(title: &str, parent: Option<&Page>) -> laravel::Result<Page> {
    let title = title.to_owned();
    let factory = Page::factory().state(move |page, _| page.title(&title).slug(title.to_lowercase()));

    match parent {
        Some(parent) => factory.for_(Page::parent, parent).create().await,
        None => factory.create().await,
    }
}

#[laravel::test]
async fn guests_cannot_reach_pages(app: Application) {
    app.get("/admin/pages").await.assert_redirect_to("/admin/login");
    app.get("/admin/pages/create").await.assert_redirect_to("/admin/login");
}

#[laravel::test]
async fn authors_cannot_manage_pages(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let page = Page::factory().for_(Page::author, &author).create().await?;
    let id = page.id;

    app.get("/admin/pages").acting_as(&author).await.assert_forbidden();
    app.get("/admin/pages/create")
        .acting_as(&author)
        .await
        .assert_forbidden();
    app.post("/admin/pages")
        .acting_as(&author)
        .form([("title", "Sneaky")])
        .await
        .assert_forbidden();
    app.get(format!("/admin/pages/{id}/edit"))
        .acting_as(&author)
        .await
        .assert_forbidden();
    app.put(format!("/admin/pages/{id}"))
        .acting_as(&author)
        .form([("title", "Hijacked")])
        .await
        .assert_forbidden();
    app.post(format!("/admin/pages/{id}/publication"))
        .acting_as(&author)
        .await
        .assert_forbidden();
    app.delete(format!("/admin/pages/{id}"))
        .acting_as(&author)
        .await
        .assert_forbidden();
    app.post(format!("/admin/pages/{id}/restoration"))
        .acting_as(&author)
        .await
        .assert_forbidden();
    app.delete(format!("/admin/trash/pages/{id}"))
        .acting_as(&author)
        .await
        .assert_forbidden();

    let unchanged = Page::find_or_fail(id).await?;
    assert_eq!(unchanged.title, page.title);
    assert_eq!(unchanged.status, Status::Draft);
    assert!(!unchanged.is_trashed());
    assert_eq!(Page::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn the_menu_shows_pages_only_to_roles_that_manage_them(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let editor = User::factory().editor().create().await?;

    app.get("/admin")
        .acting_as(&author)
        .await
        .assert_see_text("Posts")
        .assert_dont_see_html(r#"/admin/pages""#);
    app.get("/admin")
        .acting_as(&editor)
        .await
        .assert_see_html(r#"/admin/pages""#);

    Ok(())
}

#[laravel::test]
async fn pages_are_listed_as_a_tree(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let company = page_titled("Company", None).await?;
    page_titled("Team", Some(&company)).await?;
    page_titled("About", None).await?;

    app.get("/admin/pages")
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_view_is("admin.pages.index")
        .assert_see_text_in_order(&["About", "/about", "Company", "/company", "— Team", "/company/team"])
        .assert_see_html(r#"aria-current="page""#);

    Ok(())
}

#[laravel::test]
async fn filters_keep_the_full_path_and_reload_only_the_results(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let company = page_titled("Company", None).await?;
    page_titled("Team", Some(&company)).await?;

    app.get("/admin/pages?search=TEAM")
        .acting_as(&editor)
        .await
        .assert_see_text("/company/team")
        .assert_dont_see_text("— Team")
        .assert_dont_see_html(r#">Company<"#);

    app.get("/admin/pages?status=published")
        .acting_as(&editor)
        .header("HX-Request", "true")
        .header("HX-Target", "results")
        .await
        .assert_ok()
        .assert_see_text("No pages match these filters.")
        .assert_dont_see_html("<html");

    Ok(())
}

#[laravel::test]
async fn the_page_editor_renders(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let company = page_titled("Company", None).await?;
    page_titled("Team", Some(&company)).await?;

    app.get("/admin/pages/create")
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Editor")
        .equals("kind", json!("page"))
        .equals("entry", json!(null))
        .equals("parents.0.title", json!("Company"))
        .equals("parents.1.path", json!("/company/team"))
        .equals("parents.1.depth", json!(1))
        .satisfies("urls.save", |url: String| url.ends_with("/admin/pages"))
        .equals("urls.publication", json!(null));

    Ok(())
}

#[laravel::test]
async fn a_page_cannot_be_offered_as_its_own_parent(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let company = page_titled("Company", None).await?;
    page_titled("Team", Some(&company)).await?;
    let about = page_titled("About", None).await?;

    app.get(format!("/admin/pages/{}/edit", company.id))
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("entry.id", json!(company.id))
        .equals("entry.parent_id", json!(null))
        .missing("entry.author_id")
        .equals(
            "parents",
            json!([{ "id": about.id, "title": "About", "path": "/about", "depth": 0 }]),
        )
        .equals("urls.public", json!("http://localhost:8000/company"))
        .satisfies("urls.trash", |url: String| {
            url.ends_with(&format!("/admin/pages/{}", company.id))
        });

    Ok(())
}

#[laravel::test]
async fn editors_create_pages_under_a_parent(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let company = page_titled("Company", None).await?;
    let response = app
        .post("/admin/pages")
        .acting_as(&editor)
        .json(json!({
            "title": "Our Team",
            "slug": "",
            "content": { "version": 1, "blocks": [{ "type": "paragraph", "data": { "text": "Who we are." } }] },
            "parent_id": company.id,
        }))
        .await;

    let page = Page::query().filter(Page::slug.eq("our-team")).first_or_fail().await?;

    response
        .assert_redirect_to(format!("/admin/pages/{}/edit", page.id))
        .assert_session_has("status", "Draft saved.");
    assert_eq!(page.parent_id, Some(company.id));
    assert_eq!(page.author_id, editor.id);
    assert_eq!(page.status, Status::Draft);
    assert_eq!(page.content, blocks::from_markdown("Who we are."));

    Ok(())
}

#[laravel::test]
async fn generated_slugs_avoid_siblings_and_reserved_addresses(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let company = page_titled("Company", None).await?;
    page_titled("Team", Some(&company)).await?;
    let company_id = company.id.to_string();

    for (title, parent) in [
        ("Team", company_id.as_str()),
        ("Team", ""),
        ("Blog", ""),
        ("Blog", company_id.as_str()),
    ] {
        app.post("/admin/pages")
            .acting_as(&editor)
            .form([("title", title), ("parent_id", parent)])
            .await
            .assert_valid(&["slug", "parent_id"]);
    }

    let slugs = |parent: Option<u64>| async move {
        Page::query()
            .filter(Page::parent_id.eq(parent))
            .order_by(Page::slug)
            .get()
            .await
            .map(|pages| pages.into_iter().map(|page| page.slug).collect::<Vec<_>>())
    };

    assert_eq!(slugs(Some(company.id)).await?, ["blog", "team", "team-2"]);
    assert_eq!(slugs(None).await?, ["blog-2", "company", "team"]);

    Ok(())
}

#[laravel::test]
async fn typed_slugs_must_be_free_among_siblings_and_not_taken_by_routes(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let company = page_titled("Company", None).await?;
    page_titled("Team", Some(&company)).await?;
    let company_id = company.id.to_string();

    app.post("/admin/pages")
        .acting_as(&editor)
        .form([("title", "Team"), ("slug", "team"), ("parent_id", company_id.as_str())])
        .await
        .assert_invalid(&["slug"]);

    for reserved in ["admin", "Blog", "login", "up"] {
        app.post("/admin/pages")
            .acting_as(&editor)
            .form([("title", "Taken"), ("slug", reserved)])
            .await
            .assert_invalid(&["slug"]);
    }

    app.post("/admin/pages")
        .acting_as(&editor)
        .form([("title", "Team"), ("slug", "team")])
        .await
        .assert_valid(&["slug"]);
    app.post("/admin/pages")
        .acting_as(&editor)
        .form([
            ("title", "Company blog"),
            ("slug", "blog"),
            ("parent_id", company_id.as_str()),
        ])
        .await
        .assert_valid(&["slug"]);

    assert_eq!(Page::query().filter(Page::slug.eq("team")).count().await?, 2);
    assert_eq!(Page::query().filter(Page::slug.eq("admin")).count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn moving_a_page_checks_the_slug_under_its_new_parent(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let company = page_titled("Company", None).await?;
    page_titled("Team", Some(&company)).await?;
    let team = page_titled("Team", None).await?;

    app.put(format!("/admin/pages/{}", team.id))
        .acting_as(&editor)
        .form([
            ("title", "Team"),
            ("slug", "team"),
            ("parent_id", company.id.to_string().as_str()),
        ])
        .await
        .assert_invalid(&["slug"]);

    app.put(format!("/admin/pages/{}", team.id))
        .acting_as(&editor)
        .form([
            ("title", "Team"),
            ("slug", "people"),
            ("parent_id", company.id.to_string().as_str()),
        ])
        .await
        .assert_redirect_to(format!("/admin/pages/{}/edit", team.id))
        .assert_session_has("status", "Page saved.");

    let team = Page::find_or_fail(team.id).await?;
    assert_eq!(team.parent_id, Some(company.id));
    assert_eq!(team.slug, "people");

    Ok(())
}

#[laravel::test]
async fn a_page_cannot_move_under_itself_its_subpages_or_the_trash(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let company = page_titled("Company", None).await?;
    let team = page_titled("Team", Some(&company)).await?;
    let people = page_titled("People", Some(&team)).await?;
    let binned = Page::factory()
        .state(|page, _| page.deleted_at(laravel::now()))
        .create()
        .await?;

    for parent in [company.id, team.id, people.id, binned.id, 999_999] {
        app.put(format!("/admin/pages/{}", company.id))
            .acting_as(&editor)
            .form([("title", "Company"), ("parent_id", parent.to_string().as_str())])
            .await
            .assert_invalid(&["parent_id"]);
    }

    assert_eq!(Page::find_or_fail(company.id).await?.parent_id, None);

    app.put(format!("/admin/pages/{}", people.id))
        .acting_as(&editor)
        .form([("title", "People"), ("slug", "people"), ("parent_id", "")])
        .await
        .assert_valid(&["parent_id"]);

    assert_eq!(Page::find_or_fail(people.id).await?.parent_id, None);

    Ok(())
}

#[laravel::test]
async fn editors_publish_schedule_and_unpublish_pages(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let page = Page::factory().create().await?;
    let publication = format!("/admin/pages/{}/publication", page.id);

    app.post(&publication)
        .acting_as(&editor)
        .form([("publish_at", "")])
        .await
        .assert_redirect_to(format!("/admin/pages/{}/edit", page.id))
        .assert_session_has("status", "Page published.");
    assert_eq!(Page::find_or_fail(page.id).await?.status, Status::Published);

    app.delete(&publication)
        .acting_as(&editor)
        .await
        .assert_session_has("status", "Page moved back to drafts.");
    assert_eq!(Page::find_or_fail(page.id).await?.status, Status::Draft);

    let tomorrow = (laravel::now() + 1.day()).format("%Y-%m-%dT%H:%M");
    app.post(&publication)
        .acting_as(&editor)
        .form([("publish_at", tomorrow.as_str())])
        .await
        .assert_session_has("status", "Page scheduled.");
    assert_eq!(Page::find_or_fail(page.id).await?.status, Status::Scheduled);

    app.post(&publication)
        .acting_as(&editor)
        .form([("publish_at", "tomorrow")])
        .await
        .assert_invalid(&["publish_at"]);

    Ok(())
}

#[laravel::test]
async fn pages_with_live_subpages_stay_out_of_the_trash(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let company = page_titled("Company", None).await?;
    let team = page_titled("Team", Some(&company)).await?;

    app.delete(format!("/admin/pages/{}", company.id))
        .acting_as(&editor)
        .await
        .assert_redirect_to(format!("/admin/pages/{}/edit", company.id))
        .assert_session_has("error", "Move or trash this page's subpages first.");
    assert!(!Page::find_or_fail(company.id).await?.is_trashed());

    app.delete(format!("/admin/pages/{}", team.id))
        .acting_as(&editor)
        .await
        .assert_redirect_to("/admin/pages")
        .assert_session_has("status", "Page moved to the trash.");
    app.delete(format!("/admin/pages/{}", company.id))
        .acting_as(&editor)
        .await
        .assert_session_has("status", "Page moved to the trash.");

    app.get("/admin/pages")
        .acting_as(&editor)
        .await
        .assert_see_text("No pages yet.")
        .assert_see_text("Trash (2)");
    app.get("/admin/pages?trashed=true")
        .acting_as(&editor)
        .await
        .assert_see_text_in_order(&["Company", "— Team", "/company/team"])
        .assert_see_text("deleted for good after 30 days");

    Ok(())
}

#[laravel::test]
async fn trashed_pages_cannot_be_edited_or_published(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let page = Page::factory()
        .state(|page, _| page.title("Binned").deleted_at(laravel::now()))
        .create()
        .await?;

    app.get(format!("/admin/pages/{}/edit", page.id))
        .acting_as(&editor)
        .await
        .assert_inertia()
        .satisfies("entry.deleted_at", |deleted_at: Option<String>| deleted_at.is_some());
    app.put(format!("/admin/pages/{}", page.id))
        .acting_as(&editor)
        .form([("title", "Changed")])
        .await
        .assert_session_has("error", "Restore the page before editing it.");
    app.post(format!("/admin/pages/{}/publication", page.id))
        .acting_as(&editor)
        .await
        .assert_session_has("error", "Restore the page before publishing it.");

    let page = Page::find_or_fail(page.id).await?;
    assert_eq!(page.title, "Binned");
    assert_eq!(page.status, Status::Draft);

    Ok(())
}

#[laravel::test]
async fn restoring_needs_the_parent_out_of_the_trash(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let company = Page::factory()
        .published()
        .state(|page, _| page.deleted_at(laravel::now()))
        .create()
        .await?;
    let team = Page::factory()
        .for_(Page::parent, &company)
        .state(|page, _| page.deleted_at(laravel::now() - 1.minute()))
        .create()
        .await?;

    app.post(format!("/admin/pages/{}/restoration", team.id))
        .acting_as(&editor)
        .await
        .assert_session_has("error", "Restore the parent page first.");
    assert!(Page::find_or_fail(team.id).await?.is_trashed());

    for page in [&company, &team] {
        app.post(format!("/admin/pages/{}/restoration", page.id))
            .acting_as(&editor)
            .await
            .assert_session_has("status", "Page restored as a draft.");
    }

    let company = Page::find_or_fail(company.id).await?;
    assert!(!company.is_trashed());
    assert_eq!(company.status, Status::Draft);
    assert!(!Page::find_or_fail(team.id).await?.is_trashed());

    Ok(())
}

#[laravel::test]
async fn only_trashed_pages_without_subpages_are_deleted_for_good(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let live = Page::factory().create().await?;
    let company = Page::factory()
        .state(|page, _| page.deleted_at(laravel::now()))
        .create()
        .await?;
    let team = Page::factory()
        .for_(Page::parent, &company)
        .state(|page, _| page.deleted_at(laravel::now()))
        .create()
        .await?;

    app.delete(format!("/admin/trash/pages/{}", live.id))
        .acting_as(&editor)
        .await
        .assert_session_has("error", "Move the page to the trash first.");
    app.delete(format!("/admin/trash/pages/{}", company.id))
        .acting_as(&editor)
        .await
        .assert_session_has("error", "Delete this page's subpages first.");
    app.assert_model_exists(&live).await;
    app.assert_model_exists(&company).await;

    for page in [&team, &company] {
        app.delete(format!("/admin/trash/pages/{}", page.id))
            .acting_as(&editor)
            .await
            .assert_redirect_to("/admin/pages?trashed=true")
            .assert_session_has("status", "Page deleted for good.");
        app.assert_model_missing(page).await;
    }

    Ok(())
}
