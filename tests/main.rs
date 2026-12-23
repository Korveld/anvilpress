//! Every feature test, in one program. A program for each file would have the whole CMS linked into it, about 250 MB each
//! time, and Cargo keeps the old ones when a version or a dependency changes.

mod activity;
mod admin_api_tokens;
mod admin_block_conversions;
mod admin_dashboard;
mod admin_layout;
mod admin_media;
mod admin_menus;
mod admin_pages;
mod admin_plugins;
mod admin_posts;
mod admin_previews;
mod admin_sessions;
mod admin_settings;
mod admin_taxonomies;
mod admin_themes;
mod admin_users;
mod api;
mod archives;
mod blog;
mod create_user;
mod csrf;
mod example_plugins;
mod home;
mod hooks;
mod media_in_posts;
mod menus;
mod page_cache;
mod pages;
mod permissions;
mod plugins;
mod policies;
mod posts;
mod publishing;
mod reading;
mod registration;
mod search;
mod security_headers;
mod seeders;
mod seo;
mod site_pages;
mod sql_injection;
mod taxonomies;
mod themes;
mod trash;
mod two_factor;
mod xss;

/// Cargo doesn't look for test files by itself here (`autotests` in `Cargo.toml`), so one left out would never run...
#[test]
fn every_test_file_is_part_of_the_program() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let program = std::fs::read_to_string(root.join("main.rs")).unwrap();
    let missing: Vec<String> = std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
        .map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned())
        .filter(|name| name != "main" && !program.lines().any(|line| line == format!("mod {name};")))
        .collect();

    assert!(missing.is_empty(), "add to tests/main.rs: {missing:?}");
}
