use laravel::auth::policy;
use laravel::crypt::Encrypted;
use laravel::db::Json;
use laravel::model::{create, model};
use laravel::time::Timestamp;
use serde_json::{Map, Value};

impl Plugin {
    /// The saved settings, secret ones included, for the plugin to read...
    pub fn saved_settings(&self) -> Map<String, Value> {
        let mut settings = self.settings.as_object().cloned().unwrap_or_default();
        if let Some(secrets) = &self.secrets
            && let Ok(Value::Object(secrets)) = serde_json::from_str::<Value>(secrets.as_str())
        {
            settings.extend(secrets);
        }
        settings
    }

    /// The plugin's row, made when an admin first does anything with it...
    pub async fn for_slug(slug: &str) -> laravel::Result<Self> {
        match Plugin::query().filter(Plugin::slug.eq(slug)).first().await? {
            Some(plugin) => Ok(plugin),
            None => create!(Plugin { slug: slug }).await,
        }
    }

    /// Keys of the secret settings that have a value...
    pub fn secret_keys(&self) -> Vec<String> {
        self.secrets
            .as_ref()
            .and_then(|secrets| serde_json::from_str::<Map<String, Value>>(secrets.as_str()).ok())
            .map(|secrets| secrets.keys().cloned().collect())
            .unwrap_or_default()
    }
}

use crate::models::User;
use crate::support::plugins::manifest::AdminPage;

/// What an admin decided about an installed plugin (`support::plugins`): whether it's on, the permissions they
/// confirmed, and its settings. `failed_at` and `last_error` say why a plugin that kept failing was turned off.
#[model]
pub struct Plugin {
    pub id: u64,
    pub slug: String,
    #[default]
    pub enabled: bool,
    /// The permissions an admin confirmed, as `Permissions::list` words them...
    #[default]
    pub permissions: Json<Vec<String>>,
    /// Settings that aren't secret, an object by key...
    #[default]
    pub settings: Value,
    /// Secret settings, such as API keys: an object by key as JSON, encrypted, and never shown again...
    #[serde(skip)]
    pub secrets: Option<Encrypted<String>>,
    pub failed_at: Option<Timestamp>,
    pub last_error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A value a plugin keeps in its own storage, under a key of its choosing (`support::plugins`)...
#[model(table = "plugin_data")]
pub struct PluginData {
    pub id: u64,
    pub plugin: String,
    pub key: String,
    pub value: serde_json::Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What one field of a plugin's panel holds for a post or for a page (`support::plugins::meta`)...
#[model(table = "post_meta")]
pub struct PostMeta {
    pub id: u64,
    pub post_id: Option<u64>,
    pub page_id: Option<u64>,
    pub plugin: String,
    pub key: String,
    pub value: serde_json::Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Plugins run code inside the site and reach what their permissions allow, so only admins manage them, as
/// WordPress's `activate_plugins`...
pub struct PluginPolicy;

#[policy]
impl PluginPolicy {
    pub fn manage(user: &User) -> bool {
        user.is_admin()
    }

    /// A plugin's page is for the role its manifest names and those above it...
    pub fn open_page(user: &User, page: &AdminPage) -> bool {
        anvilpress_plugin_api::admin::Role::from(user.role) >= page.role
    }
}
