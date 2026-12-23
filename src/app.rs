use laravel::foundation::ApplicationBuilder;
use laravel::head::{Head, Robots};
use laravel::http::middleware::{ConvertEmptyStringsToNull, TrimStrings};
use laravel::time::ToSpan;
use laravel::validation::PasswordRule;
use laravel::{Application, inertia, model};

use crate::config::security::Security;
use crate::http::middleware::{HandleInertiaRequests, example_middleware, security_headers};
use crate::models::User;
use crate::routes;
use crate::support::hooks::{self, Hooks};
use crate::support::plugins::{self, Plugins};
use crate::support::themes::{self, Themes};

laravel::db::migrations!(fn migrations = "database/migrations");

const BLOCK_DOCUMENT_FIELDS: [&str; 2] = ["content", "content.*"];

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            // "Remember me" lasts a month rather than the framework's 400 days: a lost laptop stays signed in to the
            // admin for no longer than that...
            auth.session::<model::Users<User>>().remember_for(30.days());
        })
        .with_services(|app| {
            // Long passwords outlast guessing better than character classes do; bcrypt stops at 72 bytes, and
            // `Password` already rejects anything longer...
            app.instance(PasswordRule::min(12));
            app.instance(Hooks::default());
            plugins::register(app);
            themes::register(app);
        })
        .booted(async |app| {
            themes::report_broken(&*app.resolve::<Themes>().await?);
            let installed = app.resolve::<Plugins>().await?;
            plugins::report_broken(&installed);
            // A database that isn't there yet (a fresh install before `migrate`) mustn't stop the application...
            if let Err(error) = plugins::restore(&installed).await {
                tracing::error!(%error, "couldn't turn on the plugins that were on");
            }

            laravel::Result::Ok(())
        })
        .with_views(|views, _| {
            views.share("app_version", env!("CARGO_PKG_VERSION"));
            views.minijinja(|environment| {
                environment.add_filter("file_size", crate::support::files::human_size);
                environment.add_function("hook", hooks::template_hook);
            });
        })
        .with_head(|head, _| {
            head.errors(Head::new().robots([Robots::NoIndex, Robots::Follow]));
            head.error(404, Head::new().title("Page not found"));
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, config| {
            // A wrong address stops the application at once, rather than leave it without HSTS and with the proxy's
            // address for everyone's...
            let proxies = &config.section::<Security>().trusted_proxies;
            if !proxies.is_empty() {
                middleware.trust_proxies(proxies.iter().map(|proxy| proxy.trim()));
            }
            // A block document is content as written: spaces at the edges of text and code, and empty fields, are
            // part of it. `Document::parse` checks it instead.
            middleware.replace(TrimStrings::except(BLOCK_DOCUMENT_FIELDS));
            middleware.replace(ConvertEmptyStringsToNull::except(BLOCK_DOCUMENT_FIELDS));
            middleware.append(security_headers);
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(example_middleware);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
