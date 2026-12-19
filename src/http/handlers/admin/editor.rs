use laravel::validation::invalid;
use serde::Serialize;
use serde_json::Value;

use crate::support::blocks::Document;

/// Where the content editor sends each action, built from the routes so a renamed route can't break it...
#[derive(Serialize)]
pub struct EditorUrls {
    pub index: String,
    pub save: String,
    pub preview: String,
    pub block_conversions: String,
    pub media_library: String,
    pub publication: Option<String>,
    pub restoration: Option<String>,
    pub trash: Option<String>,
    pub delete_forever: Option<String>,
    pub public: Option<String>,
}

/// The document the editor sent, checked and cleaned; a missing one is empty. A wrong block fails the `content`
/// field like any other validation error.
pub fn content(value: Option<Value>) -> laravel::Result<Document> {
    match value {
        None | Some(Value::Null) => Ok(Document::default()),
        Some(value) => match Document::parse(value) {
            Ok(document) => Ok(document),
            Err(error) => invalid!(content => error.to_string()),
        },
    }
}
