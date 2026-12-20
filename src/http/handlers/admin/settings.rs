use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::validation::invalid;
use laravel::view::View;
use serde::Serialize;

use crate::config::page_cache::PageCache;
use crate::models::{DATE_FORMATS, LANGUAGES, SettingsPolicy, SiteSettings, TIME_FORMATS, User, WEEKDAYS};
use crate::support::search;

/// A format radio's value: one of the presets, or `custom` with the format in the matching `*_custom` field...
const CUSTOM: &str = "custom";

#[laravel::input]
#[validate(authorize(SettingsPolicy::manage))]
pub struct UpdateSettings {
    #[validate(required, max_length(100))]
    name: String,
    #[validate(max_length(300))]
    description: Option<String>,
    #[validate(required)]
    language: String,
    #[validate(required)]
    timezone: String,
    #[validate(required)]
    date_format: String,
    #[validate(max_length(50))]
    date_format_custom: Option<String>,
    #[validate(required)]
    time_format: String,
    #[validate(max_length(50))]
    time_format_custom: Option<String>,
    #[validate(required, between(0, 6))]
    week_starts_on: u8,
}

/// What the preview next to a format shows while the admin picks one, sent by htmx as the form changes...
#[laravel::query]
pub struct FormatPreview {
    date_format: Option<String>,
    date_format_custom: Option<String>,
    time_format: Option<String>,
    time_format_custom: Option<String>,
}

/// A format option: the strftime format and how it renders right now...
#[derive(Serialize)]
struct FormatChoice {
    format: &'static str,
    example: String,
}

pub async fn edit(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<View> {
    user.authorize(SettingsPolicy::manage, ()).await?;

    let settings = SiteSettings::load().await?;
    let preview: FormatPreview = request.query().await?;
    let now = laravel::now().timestamp();
    let example = |format: &str| SiteSettings::format(now, format, &settings.timezone);

    let date_format = chosen(preview.date_format, preview.date_format_custom).unwrap_or(settings.date_format.clone());
    let time_format = chosen(preview.time_format, preview.time_format_custom).unwrap_or(settings.time_format.clone());
    let date_preview = example(&date_format).unwrap_or_else(|_| "That format has an unknown directive.".to_owned());
    let time_preview = example(&time_format).unwrap_or_else(|_| "That format has an unknown directive.".to_owned());

    let fragment = match request.header("hx-target") {
        Some("date-preview") => Some("date_preview"),
        Some("time-preview") => Some("time_preview"),
        _ => None,
    };
    if let Some(block) = fragment {
        return Ok(view("admin.settings.edit", data! { date_preview, time_preview }).fragment(block));
    }

    let date_formats: Vec<FormatChoice> = DATE_FORMATS
        .iter()
        .map(|format| {
            Ok(FormatChoice {
                format,
                example: example(format)?,
            })
        })
        .collect::<laravel::Result<_>>()?;
    let time_formats: Vec<FormatChoice> = TIME_FORMATS
        .iter()
        .map(|format| {
            Ok(FormatChoice {
                format,
                example: example(format)?,
            })
        })
        .collect::<laravel::Result<_>>()?;
    let date_is_custom = !DATE_FORMATS.contains(&settings.date_format.as_str());
    let time_is_custom = !TIME_FORMATS.contains(&settings.time_format.as_str());

    let clock = settings.timezone_now()?;
    let page_cache = laravel::config().section::<PageCache>().clone();
    let page_cache_minutes = page_cache.ttl.as_secs() / 60;
    let page_cache_enabled = page_cache.enabled;
    let languages: Vec<(&str, &str)> = LANGUAGES.to_vec();
    let timezones: Vec<(String, String)> = SiteSettings::timezones()
        .into_iter()
        .map(|name| (name.clone(), name.replace('_', " ")))
        .collect();
    let weekdays: Vec<(String, &str)> = WEEKDAYS
        .iter()
        .enumerate()
        .map(|(day, name)| (day.to_string(), *name))
        .collect();

    Ok(view(
        "admin.settings.edit",
        data! {
            settings,
            languages,
            timezones,
            clock,
            date_formats,
            time_formats,
            date_is_custom,
            time_is_custom,
            date_preview,
            time_preview,
            weekdays,
            page_cache_enabled,
            page_cache_minutes,
        },
    ))
}

pub async fn update(Valid(form): Valid<UpdateSettings>) -> laravel::Result<Redirect> {
    if !SiteSettings::is_language(&form.language) {
        invalid!(language => "Choose one of the listed languages.");
    }

    if !SiteSettings::is_timezone(&form.timezone) {
        invalid!(timezone => "Choose one of the listed time zones.");
    }

    let Some(date_format) =
        chosen(Some(form.date_format), form.date_format_custom).filter(|f| SiteSettings::is_format(f))
    else {
        invalid!(date_format_custom => "Enter a date format with known % directives, such as %d/%m/%Y.");
    };

    let Some(time_format) =
        chosen(Some(form.time_format), form.time_format_custom).filter(|f| SiteSettings::is_format(f))
    else {
        invalid!(time_format_custom => "Enter a time format with known % directives, such as %H:%M.");
    };

    let current = SiteSettings::load().await?;
    if current.language != form.language {
        search::rebuild_index(&form.language).await?;
    }

    SiteSettings {
        name: form.name.trim().to_owned(),
        description: form.description.as_deref().unwrap_or_default().trim().to_owned(),
        language: form.language,
        timezone: form.timezone,
        date_format,
        time_format,
        week_starts_on: form.week_starts_on,
        ..current
    }
    .save()
    .await?;

    Ok(redirect!(edit).with("status", "Settings saved."))
}

/// The format a radio group stands for: the preset it names, or the custom field's format when `custom` is picked...
fn chosen(choice: Option<String>, custom: Option<String>) -> Option<String> {
    match choice.as_deref() {
        Some(CUSTOM) => custom.filter(|format| !format.trim().is_empty()),
        Some(_) => choice,
        None => None,
    }
}
