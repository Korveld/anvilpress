use laravel::auth::Authenticate;
use laravel::http::middleware::LimitUploads;
use laravel::prelude::*;

use crate::http::guards::ApiTokens;
use crate::http::handlers::api;
use crate::http::middleware::{remember_api_source, require_token, require_write, throttle_api};

pub fn routes(route: &mut Router) {
    // A bearer token or a guest; the session's cookie means nothing here, so no request needs a CSRF token...
    route
        .prefix("/v1")
        .middleware((
            Authenticate::via::<ApiTokens>().optional(),
            throttle_api,
            remember_api_source,
        ))
        .group(|route| {
            // What the site shows, for guests too; a token adds what its user may see...
            route.get("/site", api::site::show);
            route.get("/menus", api::menus::index);
            route.get("/posts", api::posts::index);
            route.get("/posts/by-slug/{slug}", api::posts::by_slug::show);
            route.get("/posts/{id}", api::posts::show);
            route.get("/pages", api::pages::index);
            route.get("/pages/by-path/{*path}", api::pages::by_path::show);
            route.get("/pages/{id}", api::pages::show);
            route.get("/categories", api::categories::index);
            route.get("/categories/by-slug/{slug}", api::categories::by_slug::show);
            route.get("/categories/{category}", api::categories::show);
            route.get("/tags", api::tags::index);
            route.get("/tags/by-slug/{slug}", api::tags::by_slug::show);
            route.get("/tags/{tag}", api::tags::show);

            route.middleware(require_token).group(|route| {
                route.get("/me", api::me::show);
                route.get("/media", api::media::index);
                route.get("/media/{media}", api::media::show);
            });

            route.middleware(require_write).group(|route| {
                route.post("/posts", api::posts::store);
                route.patch("/posts/{post}", api::posts::update);
                route.delete("/posts/{post}", api::posts::destroy);
                route.post("/pages", api::pages::store);
                route.patch("/pages/{page}", api::pages::update);
                route.delete("/pages/{page}", api::pages::destroy);
                route.post("/categories", api::categories::store);
                route.patch("/categories/{category}", api::categories::update);
                route.delete("/categories/{category}", api::categories::destroy);
                route.post("/tags", api::tags::store);
                route.patch("/tags/{tag}", api::tags::update);
                route.delete("/tags/{tag}", api::tags::destroy);
                // One file of up to MAX_UPLOAD_KILOBYTES, plus the form around it...
                route
                    .post("/media", api::media::store)
                    .middleware(LimitUploads::megabytes(11));
                route.delete("/media/{media}", api::media::destroy);
            });
        });
}
