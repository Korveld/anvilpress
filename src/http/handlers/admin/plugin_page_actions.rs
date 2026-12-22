use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::{Map, Value, json};

use crate::actions;
use crate::models::{PluginPolicy, User};
use crate::support::plugins::Plugins;
use crate::support::plugins::pages::Outcome;

/// Carries out an action of a plugin's page. The form sends the action's fields as `{action}[{key}]`, so the errors
/// and old input of several forms on one page stay apart. The script beside a page's frame sends the same as JSON and
/// gets JSON back.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params((slug, page, action)): Params<(String, String, String)>,
    installed: Inject<Plugins>,
    request: Request,
) -> laravel::Result<Response> {
    let plugin = installed
        .get(&slug)
        .filter(|plugin| plugin.is_enabled())
        .or_abort(404)?;
    let page = plugin.page(&page).or_abort(404)?;
    user.authorize(PluginPolicy::open_page, page).await?;
    let action = page.action(&action).or_abort(404)?;

    let wants_json = request.expects_json();
    let session = request.session()?.clone();
    let mut form: Map<String, Value> = request.parse()?;
    let input = match form.remove(&action.name) {
        Some(Value::Object(input)) => input,
        _ => Map::new(),
    };

    let outcome = actions::plugins::run_page_action(&plugin, page, action, &user, &input).await?;
    if wants_json {
        return Ok(match outcome {
            Ok(Outcome::Done { message, to, data }) => {
                // The page it goes to says it...
                if let (Some(message), Some(_)) = (&message, &to) {
                    session.flash("status", message);
                }
                Json(json!({ "message": message, "to": to, "data": data })).into_response()
            }
            Ok(Outcome::Refused(errors)) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "message": errors.values().next(), "errors": errors })),
            )
                .into_response(),
            Err(_) => (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": failure(&plugin.manifest.name) })),
            )
                .into_response(),
        });
    }

    match outcome {
        Ok(Outcome::Done { message, to, .. }) => {
            let redirect = match to {
                Some(address) => Redirect::to(address),
                None => Redirect::back(),
            };
            Ok(match message {
                Some(message) => redirect.with("status", message),
                None => redirect,
            }
            .into_response())
        }
        Ok(Outcome::Refused(errors)) => {
            let mut invalid = InvalidInput::new();
            for (field, message) in errors {
                invalid.add(format!("{}.{field}", action.name), message);
            }
            Err(invalid.into())
        }
        Err(_) if plugin.is_enabled() => Err(InvalidInput::new()
            .with(&action.name, failure(&plugin.manifest.name))
            .into()),
        // It failed once too often, and its pages went with it...
        Err(_) => Ok(Redirect::to("/admin")
            .with(
                "error",
                format!("{} kept failing and was turned off.", plugin.manifest.name),
            )
            .into_response()),
    }
}

fn failure(plugin: &str) -> String {
    format!("{plugin} couldn't do that: something went wrong in the plugin.")
}
