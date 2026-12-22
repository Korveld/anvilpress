use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::{CacheHeaders, LimitUploads, PreventRequestForgery};
use laravel::prelude::*;
use laravel::routing::{Action, resource};
use laravel::session::StartSession;

use crate::http::handlers::admin::{categories, menus, pages, posts, tags, users};
use crate::http::handlers::{
    admin, blog, category_archives, feeds, home, plugin_assets, plugin_ui, robots, search, site_pages, sitemaps,
    tag_archives, theme_assets,
};
use crate::http::middleware::{
    canonical_page, remember_activity_source, serve_cached_pages, share_admin_context, share_site_settings,
};

pub fn routes(route: &mut Router) {
    // The public site starts no session, so guests get no cookies and their pages can come from the page cache...
    route
        .middleware(public_site())
        .without_middleware::<StartSession>()
        .without_middleware::<PreventRequestForgery>()
        .group(|route| {
            route.middleware(canonical_page).group(|route| {
                route.get("/", home::show);
                route.get("/blog", blog::index);
                route.get("/category/{slug}", category_archives::show);
                route.get("/tag/{slug}", tag_archives::show);
                route.get("/search", search::index);
            });
            route.get("/blog/{slug}", blog::show);
            route.get("/feed", feeds::show);
            route.get("/sitemap.xml", sitemaps::show);
            route.get("/robots.txt", robots::show);
        });

    // Static files need neither a session nor the site's settings...
    route
        .get("/themes/{theme}/{*path}", theme_assets::show)
        .without_middleware::<StartSession>()
        .without_middleware::<PreventRequestForgery>();
    route
        .get("/plugins/{plugin}/{*path}", plugin_assets::show)
        .without_middleware::<StartSession>()
        .without_middleware::<PreventRequestForgery>();
    route
        .get("/plugin-ui/{plugin}/{*path}", plugin_ui::show)
        .without_middleware::<StartSession>()
        .without_middleware::<PreventRequestForgery>();

    route
        .prefix("/admin")
        .middleware((share_site_settings, remember_activity_source))
        .group(|route| {
            route.middleware(RedirectIfAuthenticated).group(|route| {
                route.get("/login", admin::sessions::create);
                route.post("/login", admin::sessions::store);
                route.get("/two-factor-challenge", admin::two_factor_challenges::create);
                route.post("/two-factor-challenge", admin::two_factor_challenges::store);
            });

            route.middleware((Authenticate, share_admin_context)).group(|route| {
                route.get("/", admin::dashboard::show);
                route.post("/logout", admin::sessions::destroy);
                route.get("/profile", admin::profile::edit);
                route.put("/profile", admin::profile::update);
                route.put("/profile/password", admin::profile_passwords::update);
                route.get("/profile/two-factor", admin::profile_two_factor::show);
                route.post("/profile/two-factor", admin::profile_two_factor::store);
                route.delete("/profile/two-factor", admin::profile_two_factor::destroy);
                route.post(
                    "/profile/two-factor/confirmation",
                    admin::two_factor_confirmations::store,
                );
                route.post("/profile/two-factor/recovery-codes", admin::recovery_codes::store);
                route.get("/profile/api-tokens", admin::api_tokens::index);
                route.post("/profile/api-tokens", admin::api_tokens::store);
                route.delete("/api-tokens/{api_token}", admin::api_tokens::destroy);
                route.get("/settings", admin::settings::edit);
                route.put("/settings", admin::settings::update);
                route.get("/settings/reading", admin::reading_settings::edit);
                route.put("/settings/reading", admin::reading_settings::update);
                route.delete("/cached-pages", admin::cached_pages::destroy);
                route.get("/activity", admin::activity::index);
                route.get("/styleguide", admin::styleguide::show);
                route.get("/plugins", admin::plugins::index);
                route.post("/plugins/{plugin}/activation", admin::plugin_activations::store);
                route.delete("/plugins/{plugin}/activation", admin::plugin_activations::destroy);
                route.get("/plugins/{plugin}/settings", admin::plugin_settings::edit);
                route.put("/plugins/{plugin}/settings", admin::plugin_settings::update);
                route.get("/p/{plugin}/{plugin_page}", admin::plugin_pages::show);
                route.post(
                    "/p/{plugin}/{plugin_page}/{plugin_action}",
                    admin::plugin_page_actions::store,
                );
                route.get("/themes", admin::themes::index);
                route.post("/themes/{theme}/activation", admin::theme_activations::store);
                route.get("/themes/{theme}/screenshot", admin::theme_screenshots::show);
                resource!(menus).except([Action::Create, Action::Show]);

                resource!(posts).except([Action::Show]);
                route.post("/posts/{post}/publication", admin::published_posts::store);
                route.delete("/posts/{post}/publication", admin::published_posts::destroy);
                route.post("/posts/{post}/restoration", admin::restored_posts::store);
                route.delete("/trash/{post}", admin::trashed_posts::destroy);
                resource!(pages).except([Action::Show]);
                route.post("/pages/{page}/publication", admin::published_pages::store);
                route.delete("/pages/{page}/publication", admin::published_pages::destroy);
                route.post("/pages/{page}/restoration", admin::restored_pages::store);
                route.delete("/trash/pages/{page}", admin::trashed_pages::destroy);
                route.post("/previews", admin::previews::store);
                route.post("/block-conversions", admin::block_conversions::store);
                resource!(categories).except([Action::Create, Action::Show]);
                resource!(tags).except([Action::Create, Action::Show]);
                resource!(users).except([Action::Show]);
                route.delete("/users/{user}/two-factor", admin::user_two_factor::destroy);
                route.get("/media", admin::media::index);
                // Twenty files of up to MAX_UPLOAD_KILOBYTES each, plus the form around them...
                route
                    .post("/media", admin::media::store)
                    .middleware(LimitUploads::megabytes(210));
                route.get("/media/{media}", admin::media::show);
                route.put("/media/{media}", admin::media::update);
                route.delete("/media/{media}", admin::media::destroy);
                route.get("/media-library", admin::media_library::index);
                route
                    .post("/media-library", admin::media_library::store)
                    .middleware(LimitUploads::megabytes(210));
                route.post("/media-folders", admin::media_folders::store);
                route.put("/media-folders/{media_folder}", admin::media_folders::update);
                route.delete("/media-folders/{media_folder}", admin::media_folders::destroy);
            });
        });

    // Pages live at the paths of their slugs, so they take whatever no route or file in `public/` claims...
    route
        .fallback(site_pages::show)
        .middleware(public_site())
        .without_middleware::<StartSession>()
        .without_middleware::<PreventRequestForgery>();
}

/// What every public page passes through: an ETag for browsers' `304`s, the page cache for guests, and then, for
/// pages the cache doesn't have, the site's settings, theme and menus...
fn public_site() -> (CacheHeaders, serve_cached_pages, share_site_settings) {
    (
        CacheHeaders::new().no_cache().etag(),
        serve_cached_pages,
        share_site_settings,
    )
}
