use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::{Map, Value};

use crate::actions;
use crate::models::{PluginPolicy, User};
use crate::support::plugins::Plugins;
use crate::support::plugins::pages::Outcome;

/// Carries out an action of a plugin's page. The form sends the action's fields as `{action}[{key}]`, so the errors
/// and old input of several forms on one page stay apart.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params((slug, page, action)): Params<(String, String, String)>,
    installed: Inject<Plugins>,
    request: Request,
) -> laravel::Result<Redirect> {
    let plugin = installed
        .get(&slug)
        .filter(|plugin| plugin.is_enabled())
        .or_abort(404)?;
    let page = plugin.page(&page).or_abort(404)?;
    user.authorize(PluginPolicy::open_page, page).await?;
    let action = page.action(&action).or_abort(404)?;

    let mut form: Map<String, Value> = request.parse()?;
    let input = match form.remove(&action.name) {
        Some(Value::Object(input)) => input,
        _ => Map::new(),
    };

    match actions::plugins::run_page_action(&plugin, page, action, &user, &input).await? {
        Ok(Outcome::Done { message, to }) => {
            let redirect = match to {
                Some(address) => Redirect::to(address),
                None => Redirect::back(),
            };
            Ok(match message {
                Some(message) => redirect.with("status", message),
                None => redirect,
            })
        }
        Ok(Outcome::Refused(errors)) => {
            let mut invalid = InvalidInput::new();
            for (field, message) in errors {
                invalid.add(format!("{}.{field}", action.name), message);
            }
            Err(invalid.into())
        }
        Err(_) if plugin.is_enabled() => Err(InvalidInput::new()
            .with(
                &action.name,
                format!(
                    "{} couldn't do that: something went wrong in the plugin.",
                    plugin.manifest.name
                ),
            )
            .into()),
        // It failed once too often, and its pages went with it...
        Err(_) => Ok(Redirect::to("/admin").with(
            "error",
            format!("{} kept failing and was turned off.", plugin.manifest.name),
        )),
    }
}
