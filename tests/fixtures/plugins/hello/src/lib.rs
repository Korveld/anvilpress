//! A well-behaved plugin that uses every host function: it greets readers below each post's content (with the
//! greeting from its settings), remembers the last post published in its storage, and shows that post's title and a
//! number fetched from `api.example.com` after a post's content.

use extism_pdk::*;
use serde_json::{Value, json};

#[host_fn]
extern "ExtismHost" {
    fn log(input: String) -> String;
    fn setting_get(input: String) -> String;
    fn content_get(input: String) -> String;
    fn storage_get(input: String) -> String;
    fn storage_set(input: String) -> String;
    fn http_fetch(input: String) -> String;
}

/// Calls a host function with a JSON value and returns what it answered under `ok`...
fn host(function: unsafe fn(String) -> Result<String, Error>, input: Value) -> FnResult<Value> {
    let output = unsafe { function(input.to_string())? };
    let mut output: Value = serde_json::from_str(&output)?;

    Ok(output.get_mut("ok").map(Value::take).unwrap_or(Value::Null))
}

#[plugin_fn]
pub fn content_render(input: String) -> FnResult<String> {
    let input: Value = serde_json::from_str(&input)?;
    let html = input["value"].as_str().unwrap_or_default();
    let greeting = host(setting_get, json!({ "key": "greeting" }))?;
    let greeting = greeting.as_str().unwrap_or("Hello");

    Ok(json!({ "value": format!(r#"{html}<p class="hello">{greeting} from a plugin</p>"#) }).to_string())
}

#[plugin_fn]
pub fn post_published(input: String) -> FnResult<String> {
    let input: Value = serde_json::from_str(&input)?;
    let id = input["payload"]["id"].clone();
    host(storage_set, json!({ "key": "last_published", "value": id }))?;
    host(log, json!({ "level": "info", "message": format!("post {id} was published") }))?;

    Ok("{}".to_owned())
}

#[plugin_fn]
pub fn post_after_content(input: String) -> FnResult<String> {
    let input: Value = serde_json::from_str(&input)?;
    let html = input["value"].as_str().unwrap_or_default();

    let last = host(storage_get, json!({ "key": "last_published" }))?;
    let title = match last.as_u64() {
        Some(id) => host(content_get, json!({ "kind": "post", "id": id }))?["title"]
            .as_str()
            .unwrap_or("nothing")
            .to_owned(),
        None => "nothing".to_owned(),
    };
    let response = host(http_fetch, json!({ "url": "https://api.example.com/readers" }))?;
    let readers: Value = serde_json::from_str(response["body"].as_str().unwrap_or("{}")).unwrap_or_default();

    Ok(json!({
        "value": format!(
            r#"{html}<p class="latest">Latest: {title}; readers: {}</p>"#,
            readers["count"]
        ),
    })
    .to_string())
}
