use laravel::db::seeder;
use laravel::model::create;
use laravel::time::ToSpan;

use crate::models::{Category, Menu, MenuItem, MenuItemKind, Page, Post, Status, Tag, User};
use crate::support::blocks;

/// Demo content for local development; every account's password is `password`...
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    let admin = create!(User::factory().admin() {
        name: "Admin",
        email: "admin@example.com",
    })
    .await?;
    let editor = create!(User::factory().editor() {
        name: "Editor",
        email: "editor@example.com",
    })
    .await?;
    let author = create!(User::factory() {
        name: "Author",
        email: "author@example.com",
    })
    .await?;

    let news = create!(Category {
        name: "News",
        slug: "news"
    })
    .await?;
    let guides = create!(Category {
        name: "Guides",
        slug: "guides"
    })
    .await?;
    let rust = create!(Tag {
        name: "rust",
        slug: "rust"
    })
    .await?;
    let security = create!(Tag {
        name: "security",
        slug: "security"
    })
    .await?;

    let hello = create!(Post::factory().published() {
        author: &admin,
        title: "Hello, AnvilPress",
        slug: "hello-anvilpress",
        content: blocks::from_markdown(
            "AnvilPress is a WordPress-style CMS written in Rust.\n\nThis post was created by the database seeder.",
        ),
    })
    .await?;
    hello.categories().attach(&news).await?;
    hello.tags().attach([&rust, &security]).await?;

    let posts = Post::factory()
        .published()
        .count(5)
        .for_(Post::author, &author)
        .has(Post::categories, &guides)
        .create()
        .await?;
    for post in &posts {
        post.tags().attach(&rust).await?;
    }

    create!(Post::factory() {
        author: &author,
        title: "A draft nobody can see yet",
        slug: "draft",
    })
    .await?;

    create!(Post::factory() {
        author: &editor,
        title: "Coming soon",
        slug: "coming-soon",
        content: blocks::from_markdown("The scheduler publishes this post two minutes after seeding."),
        status: Status::Scheduled,
        published_at: laravel::now() + 2.minutes(),
    })
    .await?;

    let about = create!(Page::factory().published() {
        author: &admin,
        title: "About",
        slug: "about",
    })
    .await?;
    let team = create!(Page::factory().published() {
        parent: &about,
        author: &editor,
        title: "Team",
        slug: "team",
    })
    .await?;
    create!(Page::factory() {
        author: &editor,
        title: "Contact",
        slug: "contact",
    })
    .await?;

    let header = create!(Menu {
        name: "Header",
        location: "primary"
    })
    .await?;
    let about_item = create!(MenuItem {
        menu_id: header.id,
        position: 0,
        kind: MenuItemKind::Page,
        target_id: about.id,
    })
    .await?;
    create!(MenuItem {
        menu_id: header.id,
        parent_id: about_item.id,
        position: 0,
        kind: MenuItemKind::Page,
        target_id: team.id,
    })
    .await?;
    for (position, category) in [(1, &news), (2, &guides)] {
        create!(MenuItem {
            menu_id: header.id,
            position: position,
            kind: MenuItemKind::Category,
            target_id: category.id,
        })
        .await?;
    }

    Ok(())
}
