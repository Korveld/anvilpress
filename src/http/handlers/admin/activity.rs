use std::collections::{HashMap, HashSet};

use laravel::auth::Authenticated;
use laravel::db::Condition;
use laravel::prelude::*;
use laravel::time::{Timestamp, civil};
use laravel::view::View;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::handlers::admin::{categories, media, menus, pages, plugins, posts, tags, users};
use crate::models::{Activity, ActivityPolicy, Category, Media, Menu, Page, Plugin, Post, SiteSettings, Tag, User};
use crate::support::activity;

#[laravel::query]
#[derive(Serialize)]
pub struct ActivityFilters {
    /// A user's id, or `system` for what the scheduler and console commands did...
    #[validate(max_length(20))]
    actor: Option<String>,
    area: Option<Area>,
    /// The first and last days to show, in the site's time zone...
    from: Option<civil::Date>,
    to: Option<civil::Date>,
}

/// Groups of actions to filter by, named for what they are about...
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
enum Area {
    Posts,
    Pages,
    Terms,
    Media,
    Menus,
    Users,
    SignIns,
    Site,
}

const AREAS: [(&str, &str); 8] = [
    ("posts", "Posts"),
    ("pages", "Pages"),
    ("terms", "Categories and tags"),
    ("media", "Media"),
    ("menus", "Menus"),
    ("users", "Users"),
    ("sign_ins", "Sign-ins"),
    ("site", "Settings, themes and plugins"),
];

impl Area {
    fn condition(self) -> Condition {
        let prefixes: &[&str] = match self {
            Area::Posts => &["post."],
            Area::Pages => &["page."],
            Area::Terms => &["category.", "tag."],
            Area::Media => &["media.", "media_folder."],
            Area::Menus => &["menu."],
            Area::Users => &["user.", "api_token."],
            Area::SignIns => &["login.", "logout"],
            Area::Site => &["settings.", "theme.", "page_cache.", "plugin."],
        };

        prefixes
            .iter()
            .map(|prefix| Activity::action.like(format!("{prefix}%")))
            .reduce(|all, next| all | next)
            .expect("every area has a prefix")
    }
}

/// An entry as the log page shows it...
#[derive(Serialize)]
struct Row {
    entry: Activity,
    when: String,
    actor: String,
    summary: String,
    /// The admin page of the entry's subject, while it still exists...
    link: Option<String>,
    details: Vec<String>,
}

pub async fn index(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<View> {
    user.authorize(ActivityPolicy::view_any, ()).await?;

    let filters: ActivityFilters = request.query().await?;
    let settings = SiteSettings::current().await?;

    // Like the other filters, a bad value from an old link is dropped rather than refused...
    let actor = match filters.actor.as_deref() {
        Some("system") => Some(Activity::user_id.is_null()),
        Some(id) => id.parse::<u64>().ok().map(|id| Activity::user_id.eq(id)),
        None => None,
    };
    let from = match filters.from {
        Some(day) => Some(start_of(day, &settings.timezone)?),
        None => None,
    };
    let to = match filters.to {
        Some(day) => Some(start_of(day.tomorrow()?, &settings.timezone)?),
        None => None,
    };

    let entries = Activity::query()
        .filter(actor)
        .filter(filters.area.map(Area::condition))
        .filter(from.map(|from| Activity::created_at.ge(from)))
        .filter(to.map(|to| Activity::created_at.lt(to)))
        .order_by(Activity::created_at.desc())
        .order_by(Activity::id.desc())
        .paginate(50)
        .await?
        .appends(&filters);

    let alive = alive_subjects(entries.items()).await?;
    let entries = entries.map(|entry| row(entry, &alive, &settings));

    let people: Vec<(String, String)> = User::query()
        .order_by(User::name)
        .get()
        .await?
        .into_iter()
        .map(|user| (user.id.to_string(), user.name))
        .collect();

    let partial = request.header("hx-target") == Some("results");

    Ok(view(
        "admin.activity.index",
        data! { entries, filters, areas => AREAS, people, keep_days => activity::KEEP_DAYS },
    )
    .fragment_if(partial, "results"))
}

fn start_of(day: civil::Date, timezone: &str) -> laravel::Result<Timestamp> {
    Ok(day.in_tz(timezone)?.timestamp())
}

fn row(entry: Activity, alive: &HashSet<(String, u64)>, settings: &SiteSettings) -> Row {
    let link = match (entry.subject_type.as_deref(), entry.subject_id) {
        (Some(kind), Some(id)) if alive.contains(&(kind.to_owned(), id)) => admin_url(kind, id).ok().flatten(),
        _ => None,
    };

    Row {
        when: settings
            .format_moment(entry.created_at)
            .unwrap_or_else(|_| entry.created_at.to_string()),
        actor: actor(&entry),
        summary: summary(&entry.action),
        details: details(&entry.details, settings),
        link,
        entry,
    }
}

/// Who did it, and through which API token if not in the admin...
fn actor(entry: &Activity) -> String {
    let name = entry.user_name.as_deref().unwrap_or("System");

    match entry.details.get("token").and_then(Value::as_str) {
        Some(token) => format!("{name} via token “{token}”"),
        None => name.to_owned(),
    }
}

/// The subjects of these entries that still exist, as `(kind, id)`...
async fn alive_subjects(entries: &[Activity]) -> laravel::Result<HashSet<(String, u64)>> {
    let mut wanted: HashMap<&str, Vec<u64>> = HashMap::new();
    for entry in entries {
        if let (Some(kind), Some(id)) = (entry.subject_type.as_deref(), entry.subject_id) {
            wanted.entry(kind).or_default().push(id);
        }
    }

    let mut alive = HashSet::new();
    for (kind, ids) in wanted {
        let found: Vec<u64> = match kind {
            "post" => Post::query()
                .filter(Post::id.is_in(&ids))
                .get()
                .await?
                .iter()
                .map(|it| it.id)
                .collect(),
            "page" => Page::query()
                .filter(Page::id.is_in(&ids))
                .get()
                .await?
                .iter()
                .map(|it| it.id)
                .collect(),
            "category" => Category::query()
                .filter(Category::id.is_in(&ids))
                .get()
                .await?
                .iter()
                .map(|it| it.id)
                .collect(),
            "tag" => Tag::query()
                .filter(Tag::id.is_in(&ids))
                .get()
                .await?
                .iter()
                .map(|it| it.id)
                .collect(),
            "media" => Media::query()
                .filter(Media::id.is_in(&ids))
                .get()
                .await?
                .iter()
                .map(|it| it.id)
                .collect(),
            "menu" => Menu::query()
                .filter(Menu::id.is_in(&ids))
                .get()
                .await?
                .iter()
                .map(|it| it.id)
                .collect(),
            "user" => User::query()
                .filter(User::id.is_in(&ids))
                .get()
                .await?
                .iter()
                .map(|it| it.id)
                .collect(),
            "plugin" => Plugin::query()
                .filter(Plugin::id.is_in(&ids))
                .get()
                .await?
                .iter()
                .map(|it| it.id)
                .collect(),
            _ => Vec::new(),
        };
        alive.extend(found.into_iter().map(|id| (kind.to_owned(), id)));
    }

    Ok(alive)
}

fn admin_url(kind: &str, id: u64) -> laravel::Result<Option<String>> {
    Ok(Some(match kind {
        "post" => route!(posts::edit, id)?,
        "page" => route!(pages::edit, id)?,
        "category" => route!(categories::edit, id)?,
        "tag" => route!(tags::edit, id)?,
        "media" => route!(media::show, id)?,
        "menu" => route!(menus::edit, id)?,
        "user" => route!(users::edit, id)?,
        "plugin" => route!(plugins::index)?,
        _ => return Ok(None),
    }))
}

/// The action in words: `post.trashed` is "Moved a post to the trash"...
fn summary(action: &str) -> String {
    let special = match action {
        "login.succeeded" => "Signed in",
        "login.failed" => "Failed to sign in",
        "login.throttled" => "Was stopped for signing in too often",
        "login.locked" => "Tried to sign in to a locked account",
        "login.unlocked" => "Unlocked an account",
        "logout" => "Signed out",
        "settings.updated" => "Changed the settings",
        "theme.activated" => "Activated a theme",
        "plugin.failed" => "Turned off a plugin that kept failing",
        "plugin.enabled" => "Turned on a plugin",
        "plugin.disabled" => "Turned off a plugin",
        "plugin.settings_updated" => "Changed a plugin's settings",
        "plugin.action" => "Used a plugin's page",
        "page_cache.cleared" => "Cleared the cached pages",
        "user.role_changed" => "Changed a user's role",
        "user.password_changed" => "Changed a user's password",
        "user.two_factor_enabled" => "Turned on two-factor sign-in",
        "user.two_factor_disabled" => "Turned off two-factor sign-in",
        "user.recovery_codes_regenerated" => "Made new recovery codes",
        "api_token.created" => "Created an API token",
        "api_token.revoked" => "Revoked an API token",
        "login.two_factor_failed" => "Entered a wrong two-factor code",
        "login.recovery_code_used" => "Signed in with a recovery code",
        _ => "",
    };
    if !special.is_empty() {
        return special.to_owned();
    }

    let (kind, verb) = action.split_once('.').unwrap_or((action, ""));
    let noun = match kind {
        "media" => "a file",
        "media_folder" => "a folder",
        "category" => "a category",
        "tag" => "a tag",
        "post" => "a post",
        "page" => "a page",
        "menu" => "a menu",
        "user" => "a user",
        _ => return action.to_owned(),
    };

    match verb {
        "created" => format!("Created {noun}"),
        "uploaded" => format!("Uploaded {noun}"),
        "updated" => format!("Edited {noun}"),
        "deleted" => format!("Deleted {noun} for good"),
        "trashed" => format!("Moved {noun} to the trash"),
        "restored" => format!("Restored {noun} from the trash"),
        "published" => format!("Published {noun}"),
        "scheduled" => format!("Scheduled {noun}"),
        "unpublished" => format!("Switched {noun} to draft"),
        _ => action.to_owned(),
    }
}

/// What else an entry says, a line each...
fn details(details: &Value, settings: &SiteSettings) -> Vec<String> {
    let mut lines = Vec::new();

    let fields = activity::fields_of(details);
    if !fields.is_empty() {
        let names: Vec<String> = fields.iter().map(|field| field_name(field)).collect();
        lines.push(format!("Changed: {}", names.join(", ")));
    }
    if let (Some(from), Some(to)) = (details.get("from"), details.get("to")) {
        lines.push(format!("{} → {}", text(from), text(to)));
    }
    if let Some(role) = details.get("role") {
        lines.push(format!("Role: {}", text(role)));
    }
    if let Some(access) = details.get("access") {
        lines.push(format!("Access: {}", text(access)));
    }
    if let Some(owner) = details.get("owner") {
        lines.push(format!("Of: {}", text(owner)));
    }
    if let Some(login) = details.get("login") {
        lines.push(format!("Email: {}", text(login)));
    }
    if let Some(at) = details.get("at").and_then(Value::as_str)
        && let Ok(at) = at.parse::<Timestamp>()
        && let Ok(moment) = settings.format_moment(at)
    {
        lines.push(format!("For {moment}"));
    }
    if let (Some(name), Some(plugin)) = (details.get("name"), details.get("plugin")) {
        lines.push(format!("Plugin: {} ({})", text(name), text(plugin)));
    }
    if let (Some(page), Some(action)) = (details.get("page"), details.get("action")) {
        lines.push(format!("Page: {}, action: {}", text(page), text(action)));
    }
    if let Some(Value::Array(permissions)) = details.get("permissions") {
        let permissions: Vec<String> = permissions.iter().map(text).collect();
        lines.push(format!(
            "Permissions: {}",
            if permissions.is_empty() {
                "none".to_owned()
            } else {
                permissions.join(", ")
            }
        ));
    }
    if let Some(failures) = details.get("failures") {
        lines.push(format!("Failed calls in a row: {}", text(failures)));
    }
    if let Some(error) = details.get("error") {
        lines.push(format!(
            "Last error: {}",
            text(error).chars().take(200).collect::<String>()
        ));
    }
    if let Some(remaining) = details.get("remaining") {
        lines.push(format!("Recovery codes left: {}", text(remaining)));
    }
    if details.get("remembered") == Some(&Value::Bool(true)) {
        lines.push("With “Remember me”".to_owned());
    }

    lines
}

/// A column as people call it: `featured_media_id` is "featured media"...
fn field_name(field: &str) -> String {
    // A plugin's field, `{plugin}.{key}`, is named as its author wrote it...
    if field.contains('.') {
        return field.to_owned();
    }

    field.strip_suffix("_id").unwrap_or(field).replace('_', " ")
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "none".to_owned(),
        other => other.to_string(),
    }
}
