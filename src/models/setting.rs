use std::collections::HashMap;

use laravel::auth::policy;
use laravel::model::{model, row};
use laravel::time::{Timestamp, fmt::strtime, tz};
use serde::Serialize;
use serde_json::json;

use crate::models::{Page, User};
use crate::support::activity;

/// One site-wide setting; `SiteSettings` reads and writes them all as typed fields...
#[model]
pub struct Setting {
    pub id: u64,
    pub key: String,
    pub value: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The languages a site's content may be written in, as `<html lang>` codes with their own names...
pub const LANGUAGES: [(&str, &str); 14] = [
    ("en", "English"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("it", "Italiano"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("pt", "Português"),
    ("ru", "Русский"),
    ("tr", "Türkçe"),
    ("uk", "Українська"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("zh", "中文"),
];

/// Date formats offered as presets, in strftime syntax as the `date` filter takes it, as WordPress offers them...
pub const DATE_FORMATS: [&str; 5] = ["%B %-d, %Y", "%Y-%m-%d", "%m/%d/%Y", "%d/%m/%Y", "%d.%m.%Y"];

pub const MAX_POSTS_PER_PAGE: u64 = 100;

pub const TIME_FORMATS: [&str; 3] = ["%-I:%M %P", "%-I:%M %p", "%H:%M"];

/// Days a week may start on, numbered from Sunday as JavaScript and WordPress number them...
pub const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// The settings an admin changes on the settings page; missing ones fall back to the defaults...
#[derive(Clone, Debug, Serialize)]
pub struct SiteSettings {
    pub name: String,
    pub description: String,
    pub language: String,
    pub timezone: String,
    pub date_format: String,
    pub time_format: String,
    /// 0 for Sunday through 6 for Saturday; themes use it for calendars...
    pub week_starts_on: u8,
    /// The slug of the theme the public site renders with; `themes::active` falls back when it's gone...
    pub theme: String,
    /// The page the home page shows, as WordPress's "a static page"; none for the latest posts. With a page there,
    /// the posts move to `/blog`...
    pub front_page_id: Option<u64>,
    /// How many posts a page of the blog, an archive or the search shows, and the feed...
    pub posts_per_page: u64,
    /// The feed carries each post's whole text rather than its summary...
    pub feed_full_text: bool,
    /// Asks search engines not to index the site, as WordPress's "Discourage search engines": `noindex` on every
    /// page, `Disallow: /` in robots.txt and no sitemap...
    pub discourage_search_engines: bool,
}

/// The site's time zone right now, for the settings page: both clocks and the next daylight saving change...
#[derive(Serialize)]
pub struct TimezoneNow {
    pub universal: String,
    pub local: String,
    pub is_dst: bool,
    /// When the clocks next change and whether daylight saving time begins then; none for zones without it...
    pub next_change: Option<(String, bool)>,
}

impl SiteSettings {
    pub async fn load() -> laravel::Result<Self> {
        let mut stored: HashMap<String, String> = Setting::query()
            .get()
            .await?
            .into_iter()
            .map(|setting| (setting.key, setting.value))
            .collect();

        let mut take = |key: &str, default: String| stored.remove(key).unwrap_or(default);

        Ok(Self {
            name: take("site_name", laravel::config().app.name.clone()),
            description: take("site_description", String::new()),
            language: take("language", "en".to_owned()),
            timezone: take("timezone", "UTC".to_owned()),
            date_format: take("date_format", DATE_FORMATS[0].to_owned()),
            time_format: take("time_format", TIME_FORMATS[0].to_owned()),
            week_starts_on: take("week_starts_on", "1".to_owned()).parse().unwrap_or(1).min(6),
            theme: take("theme", crate::support::themes::DEFAULT.to_owned()),
            front_page_id: take("front_page_id", String::new()).parse().ok(),
            posts_per_page: take("posts_per_page", "10".to_owned())
                .parse()
                .unwrap_or(10)
                .clamp(1, MAX_POSTS_PER_PAGE),
            feed_full_text: take("feed_full_text", "0".to_owned()) == "1",
            discourage_search_engines: take("discourage_search_engines", "0".to_owned()) == "1",
        })
    }

    /// The page the home page shows, when one is chosen and it's published; otherwise the home page lists posts...
    pub async fn front_page(&self) -> laravel::Result<Option<Page>> {
        match self.front_page_id {
            Some(id) => Page::query().filter(Page::id.eq(id) & Page::published()).first().await,
            None => Ok(None),
        }
    }

    /// The settings as this request first read them, for the many places one page needs them...
    #[laravel::once]
    pub async fn current() -> laravel::Result<Self> {
        Self::load().await
    }

    pub async fn save(&self) -> laravel::Result<()> {
        let before = Self::load().await?;

        let rows = row!([
            Setting {
                key: "site_name",
                value: &self.name
            },
            Setting {
                key: "site_description",
                value: &self.description
            },
            Setting {
                key: "language",
                value: &self.language
            },
            Setting {
                key: "timezone",
                value: &self.timezone
            },
            Setting {
                key: "date_format",
                value: &self.date_format
            },
            Setting {
                key: "time_format",
                value: &self.time_format
            },
            Setting {
                key: "week_starts_on",
                value: &self.week_starts_on.to_string()
            },
            Setting {
                key: "theme",
                value: &self.theme
            },
            Setting {
                key: "front_page_id",
                value: &self.front_page_id.map(|id| id.to_string()).unwrap_or_default()
            },
            Setting {
                key: "posts_per_page",
                value: &self.posts_per_page.to_string()
            },
            Setting {
                key: "feed_full_text",
                value: flag(self.feed_full_text)
            },
            Setting {
                key: "discourage_search_engines",
                value: flag(self.discourage_search_engines)
            },
        ]);

        Setting::upsert(rows, [Setting::key], [Setting::value]).await?;

        // An upsert dispatches no model events, so it logs its changes itself; and every public page shows some
        // setting...
        self.log_changes(&before).await?;
        crate::support::page_cache::flush().await
    }

    /// Logs a new theme as its own entry, apart from the other settings, as the admin changes it on another page...
    async fn log_changes(&self, before: &Self) -> laravel::Result<()> {
        if self.theme != before.theme {
            let details = json!({ "from": before.theme, "to": self.theme });
            activity::record("theme.activated", None, details).await?;
        }

        let mut fields = Vec::new();
        macro_rules! compare {
            ($($field:ident),*) => {
                $(if self.$field != before.$field {
                    fields.push(stringify!($field));
                })*
            };
        }
        compare!(
            name,
            description,
            language,
            timezone,
            date_format,
            time_format,
            week_starts_on,
            front_page_id,
            posts_per_page,
            feed_full_text,
            discourage_search_engines
        );

        if fields.is_empty() {
            return Ok(());
        }

        activity::record("settings.updated", None, json!({ "fields": fields })).await
    }

    pub fn is_language(code: &str) -> bool {
        LANGUAGES.iter().any(|(known, _)| *known == code)
    }

    pub fn is_timezone(name: &str) -> bool {
        tz::db().get(name).is_ok()
    }

    /// Formats a moment in `format` and `timezone`; an unknown directive or zone is an error rather than a panic...
    pub fn format(at: Timestamp, format: &str, timezone: &str) -> laravel::Result<String> {
        Ok(strtime::format(format, &at.in_tz(timezone)?)?)
    }

    pub fn format_date(&self, at: Timestamp) -> laravel::Result<String> {
        Self::format(at, &self.date_format, &self.timezone)
    }

    /// The date and time, as WordPress shows when a post goes live: `December 19, 2026 at 3:20 pm`...
    pub fn format_moment(&self, at: Timestamp) -> laravel::Result<String> {
        Ok(format!(
            "{} at {}",
            self.format_date(at)?,
            Self::format(at, &self.time_format, &self.timezone)?
        ))
    }

    /// Whether `format` is a usable strftime format: not empty, short, and every directive known...
    pub fn is_format(format: &str) -> bool {
        !format.trim().is_empty() && format.len() <= 50 && Self::format(Timestamp::UNIX_EPOCH, format, "UTC").is_ok()
    }

    pub fn timezone_now(&self) -> laravel::Result<TimezoneNow> {
        const SHOWN: &str = "%Y-%m-%d %H:%M:%S";

        let now = laravel::now().timestamp();
        let zone = tz::db().get(&self.timezone)?;
        let is_dst = zone.to_offset_info(now).dst().is_dst();
        let next_change = zone
            .following(now)
            .find(|transition| transition.dst().is_dst() != is_dst)
            .map(|transition| -> laravel::Result<(String, bool)> {
                let at = Self::format_moment(self, transition.timestamp())?;
                Ok((at, transition.dst().is_dst()))
            })
            .transpose()?;

        Ok(TimezoneNow {
            universal: Self::format(now, SHOWN, "UTC")?,
            local: Self::format(now, SHOWN, &self.timezone)?,
            is_dst,
            next_change,
        })
    }

    /// Every IANA time zone name, sorted, for choosing one...
    pub fn timezones() -> Vec<String> {
        let mut names: Vec<String> = tz::db().available().map(|name| name.as_str().to_owned()).collect();
        names.sort();
        names
    }
}

fn flag(on: bool) -> &'static str {
    if on { "1" } else { "0" }
}

pub struct SettingsPolicy;

#[policy]
impl SettingsPolicy {
    pub fn manage(user: &User) -> bool {
        user.is_admin()
    }
}

/// Themes and menus change the whole site, so only admins manage them, as WordPress's `edit_theme_options`...
pub struct AppearancePolicy;

#[policy]
impl AppearancePolicy {
    pub fn manage(user: &User) -> bool {
        user.is_admin()
    }
}
