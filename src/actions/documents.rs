use laravel::validation::invalid;
use serde_json::Value;

use crate::support::blocks::Document;
use crate::support::plugins::content;

/// The document the editor or an API client sent, checked and cleaned, with the attributes of plugin blocks checked
/// against the fields their plugin declares; a missing one is empty. A wrong block fails the `content` field like any
/// other validation error.
pub async fn checked(value: Option<Value>) -> laravel::Result<Document> {
    let mut document = match value {
        None | Some(Value::Null) => return Ok(Document::default()),
        Some(value) => match Document::parse(value) {
            Ok(document) => document,
            Err(error) => invalid!(content => error.to_string()),
        },
    };

    match content::check_blocks(&mut document).await? {
        Ok(()) => Ok(document),
        Err(message) => invalid!(content => message),
    }
}
