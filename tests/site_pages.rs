use app::models::{Category, Page, Status, User};
use app::support::blocks;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

async fn published(title: &str, slug: &str, parent: Option<&Page>) -> laravel::Result<Page> {
    let (title, slug) = (title.to_owned(), slug.to_owned());
    let factory = Page::factory()
        .published()
        .state(move |page, _| page.title(&title).slug(&slug));

    match parent {
        Some(parent) => factory.for_(Page::parent, parent).create().await,
        None => factory.create().await,
    }
}

#[laravel::test]
async fn pages_are_found_by_the_path_of_their_slugs(app: Application) -> laravel::Result<()> {
    let company = published("Company", "company", None).await?;
    let team = published("Team", "team", Some(&company)).await?;
    let lead = Page::factory()
        .published()
        .for_(Page::parent, &team)
        .state(|page, _| {
            page.title("Lead")
                .slug("lead")
                .content(blocks::from_markdown("The lead runs the team."))
        })
        .create()
        .await?;
    published("Alumni", "alumni", Some(&team)).await?;

    app.get("/company/team/lead")
        .await
        .assert_ok()
        .assert_view_is("anvil::page")
        .assert_see_html("<title>Lead - ")
        .assert_see_html("<h1>Lead</h1>")
        .assert_see_html("<p>The lead runs the team.</p>")
        .assert_see_html(r#"<meta name="description" content="The lead runs the team.">"#)
        .assert_see_html(r#"<a href="http://localhost:8000/company">Company</a>"#)
        .assert_see_html(r#"<a href="http://localhost:8000/company/team">Team</a>"#)
        .assert_see_html(r#"<span aria-current="page">Lead</span>"#);
    app.get("/company/team")
        .await
        .assert_ok()
        .assert_see("In this section")
        .assert_see_html(r#"<a href="http://localhost:8000/company/team/alumni">Alumni</a>"#)
        .assert_see_html(r#"<a href="http://localhost:8000/company/team/lead">Lead</a>"#);
    app.get("/company")
        .await
        .assert_ok()
        .assert_dont_see_html(r#"aria-label="Breadcrumb""#);

    assert_eq!(lead.path().await?, "/company/team/lead");

    Ok(())
}

#[laravel::test]
async fn a_page_template_can_be_picked_by_slug(app: Application) -> laravel::Result<()> {
    let mut settings = app::models::SiteSettings::load().await?;
    settings.theme = "plain".to_owned();
    settings.save().await?;
    published("About", "about", None).await?;

    app.get("/about")
        .await
        .assert_ok()
        .assert_view_is("plain::index")
        .assert_see("Plain index: page About");

    Ok(())
}

#[laravel::test]
async fn hidden_pages_and_their_subpages_are_not_found(app: Application) -> laravel::Result<()> {
    let draft = Page::factory()
        .state(|page, _| page.title("Draft").slug("draft"))
        .create()
        .await?;
    published("Under a draft", "child", Some(&draft)).await?;
    Page::factory()
        .state(|page, _| {
            page.slug("future")
                .status(Status::Published)
                .published_at(laravel::now() + 1.day())
        })
        .create()
        .await?;
    Page::factory()
        .state(|page, _| {
            page.slug("scheduled")
                .status(Status::Scheduled)
                .published_at(laravel::now() + 1.day())
        })
        .create()
        .await?;
    let binned = Page::factory()
        .published()
        .state(|page, _| page.slug("binned").deleted_at(laravel::now()))
        .create()
        .await?;
    published("Under the bin", "child", Some(&binned)).await?;
    let company = published("Company", "company", None).await?;
    published("Team", "team", Some(&company)).await?;

    for path in [
        "/draft",
        "/draft/child",
        "/future",
        "/scheduled",
        "/binned",
        "/binned/child",
        "/team",
        "/company/missing",
        "/company/team/missing",
        "/missing/team",
    ] {
        app.get(path).await.assert_not_found().assert_see("Page not found");
    }

    Ok(())
}

#[laravel::test]
async fn a_trailing_slash_redirects_to_the_address_without_it(app: Application) -> laravel::Result<()> {
    let company = published("Company", "company", None).await?;
    published("Team", "team", Some(&company)).await?;

    app.get("/company/team/")
        .await
        .assert_status(301)
        .assert_header("location", "/company/team");
    app.get("/company/?ref=menu")
        .await
        .assert_status(301)
        .assert_header("location", "/company?ref=menu");
    app.get("//evil.example/").await.assert_not_found();
    app.get("/company//team").await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn slugs_in_other_scripts_are_found(app: Application) -> laravel::Result<()> {
    published("О нас", "о-нас", None).await?;

    app.get("/%D0%BE-%D0%BD%D0%B0%D1%81")
        .await
        .assert_ok()
        .assert_see_html("<h1>О нас</h1>");

    Ok(())
}

#[laravel::test]
async fn the_sites_own_routes_come_before_pages(app: Application) -> laravel::Result<()> {
    let category = published("A page named like a route", "category", None).await?;
    published("Under it", "news", Some(&category)).await?;
    Category::factory()
        .state(|category, _| category.name("News").slug("news"))
        .create()
        .await?;

    app.get("/category/news")
        .await
        .assert_ok()
        .assert_view_is("anvil::archive");
    app.get("/favicon.ico").await.assert_ok();
    app.post("/company").await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn the_editor_links_to_a_page_on_the_site(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let company = published("Company", "company", None).await?;
    let team = published("Team", "team", Some(&company)).await?;

    app.get(format!("/admin/pages/{}/edit", team.id))
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("urls.public", serde_json::json!("http://localhost:8000/company/team"));
    app.get("/admin/pages")
        .acting_as(&editor)
        .await
        .assert_see_html(r#"<a href="http://localhost:8000/company/team" target="_blank""#);

    Ok(())
}
