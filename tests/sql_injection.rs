//! What people type goes into queries as values, never as SQL: quotes, comment markers and LIKE wildcards find
//! themselves literally, or nothing, and never break a query.

use app::models::{Category, MediaFolder, Post, Tag, User};
use laravel::testing::prelude::*;

/// Input that would change a query if it were pasted into the SQL...
const HOSTILE: [&str; 12] = [
    "'",
    "\"",
    "' OR '1'='1",
    "' OR 1=1 --",
    "'; DROP TABLE posts; --",
    "1; SELECT pg_sleep(5)",
    "\\",
    "%",
    "_",
    "a & b | !c",
    "<-> :* ()",
    "$1",
];

#[laravel::test]
async fn hostile_searches_find_nothing_and_break_nothing(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    Post::factory()
        .published()
        .state(|post, _| post.title("Hello world"))
        .create()
        .await?;

    for input in HOSTILE {
        app.get(format!("/search?q={}", urlencoding(input)))
            .await
            .assert_ok()
            .assert_dont_see_text("Hello world");

        for list in [
            "/admin/posts",
            "/admin/pages",
            "/admin/categories",
            "/admin/tags",
            "/admin/users",
            "/admin/media",
            "/admin/media-library",
        ] {
            let response = app
                .get(format!("{list}?search={}", urlencoding(input)))
                .acting_as(&admin)
                .await;
            assert!(
                response.status().is_success(),
                "{list}?search={input} answered {}",
                response.status()
            );
        }
    }

    // The table is still there, with its row...
    assert_eq!(Post::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn wildcards_are_matched_literally(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    for title in ["Hello world", "100% done", "snake_case"] {
        Post::factory()
            .published()
            .state(move |post, _| post.title(title))
            .create()
            .await?;
    }

    for (search, found, missed) in [
        ("%", "100% done", "Hello world"),
        ("_", "snake_case", "Hello world"),
        ("e_c", "snake_case", "Hello world"),
    ] {
        app.get(format!("/admin/posts?search={}", urlencoding(search)))
            .acting_as(&admin)
            .await
            .assert_see_text(found)
            .assert_dont_see_text(missed);
        app.get(format!("/search?q={}", urlencoding(search)))
            .await
            .assert_see_text(found)
            .assert_dont_see_text(missed);
    }

    Ok(())
}

#[laravel::test]
async fn names_with_wildcards_only_clash_with_themselves(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    Category::factory()
        .state(|category, _| category.name("a_c").slug("a-c"))
        .create()
        .await?;
    Tag::factory()
        .state(|tag, _| tag.name("100%").slug("100"))
        .create()
        .await?;

    // `a_c` as a pattern would match `abc`, and `100%` would match `1000`...
    app.post("/admin/categories")
        .acting_as(&editor)
        .form([("name", "abc")])
        .await
        .assert_valid(&["name"]);
    app.post("/admin/tags")
        .acting_as(&editor)
        .form([("name", "1000")])
        .await
        .assert_valid(&["name"]);
    app.post("/admin/categories")
        .acting_as(&editor)
        .form([("name", "A_C")])
        .await
        .assert_invalid(&["name"]);

    app.post("/admin/media-folders")
        .acting_as(&editor)
        .form([("name", "a_c")])
        .await
        .assert_redirect();
    app.post("/admin/media-folders")
        .acting_as(&editor)
        .form([("name", "abc")])
        .await
        .assert_redirect();
    assert_eq!(MediaFolder::query().count().await?, 2);

    Ok(())
}

#[laravel::test]
async fn hostile_addresses_are_not_found(app: Application) {
    for input in HOSTILE {
        let segment = urlencoding(input);
        for path in [
            format!("/blog/{segment}"),
            format!("/category/{segment}"),
            format!("/tag/{segment}"),
            format!("/{segment}"),
            format!("/about/{segment}"),
        ] {
            let response = app.get(&path).await;
            assert!(
                matches!(response.status().as_u16(), 404 | 301),
                "{path} answered {}",
                response.status()
            );
        }
    }
}

#[laravel::test]
async fn hostile_filters_are_dropped(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    for (key, value) in [
        ("author", "1 OR 1=1"),
        ("status", "draft' --"),
        ("role", "admin'"),
        ("folder", "1;DROP TABLE media"),
        ("actor", "1 OR 1=1"),
        ("area", "posts'--"),
        ("from", "2026-01-01'--"),
        ("trashed", "true' OR '1'='1"),
    ] {
        for list in ["/admin/posts", "/admin/users", "/admin/media", "/admin/activity"] {
            let address = format!("{list}?{key}={}", urlencoding(value));
            let response = app.get(&address).acting_as(&admin).await;
            assert!(
                response.status().is_success(),
                "{address} answered {}",
                response.status()
            );
        }
    }

    Ok(())
}

fn urlencoding(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'~' => (byte as char).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// SQL written by hand is a string literal: values reach it as bound parameters (`{value}`, `{...list}` in `raw!`),
/// never pasted in with `format!`. Building SQL from a variable fails this test, so it gets a second look...
#[laravel::test]
async fn hand_written_sql_is_always_a_literal() {
    const CALLS: [&str; 4] = ["raw!(", ".query(", "db::query(", "_raw("];

    let mut sources = Vec::new();
    collect_sources(std::path::Path::new("src"), &mut sources);
    collect_sources(std::path::Path::new("database"), &mut sources);
    assert!(!sources.is_empty());

    for source in sources {
        let code = std::fs::read_to_string(&source).unwrap();

        for call in CALLS {
            for (at, _) in code.match_indices(call) {
                // `Html::raw` marks trusted HTML, not SQL...
                if code[..at].ends_with("Html::") {
                    continue;
                }

                let argument = code[at + call.len()..].trim_start();
                assert!(
                    argument.starts_with('"') || argument.starts_with("r#\"") || argument.starts_with(')'),
                    "{}: `{call}` takes SQL that isn't a literal: {}",
                    source.display(),
                    argument.lines().next().unwrap_or_default(),
                );
            }
        }
    }
}

fn collect_sources(directory: &std::path::Path, sources: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_sources(&path, sources);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            sources.push(path);
        }
    }
}
