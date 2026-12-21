use laravel::model::model;
use laravel::time::Timestamp;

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
