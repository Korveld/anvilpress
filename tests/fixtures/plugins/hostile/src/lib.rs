//! Everything a plugin shouldn't do, one hook each: the host must cut each of them off and carry on.

use extism_pdk::*;
use serde_json::json;

#[host_fn]
extern "ExtismHost" {
    fn content_get(input: String) -> String;
    fn content_list(input: String) -> String;
    fn storage_set(input: String) -> String;
    fn http_fetch(input: String) -> String;
}

/// Never returns...
#[plugin_fn]
pub fn content_render(_input: String) -> FnResult<String> {
    let mut counter: u64 = 0;
    loop {
        counter = std::hint::black_box(counter.wrapping_add(1));
    }
}

/// Takes all the memory it can get...
#[plugin_fn]
pub fn post_excerpt(_input: String) -> FnResult<String> {
    let mut hoard: Vec<Vec<u8>> = Vec::new();
    loop {
        hoard.push(vec![1; 1024 * 1024]);
        std::hint::black_box(&hoard);
    }
}

#[plugin_fn]
pub fn post_after_content(_input: String) -> FnResult<String> {
    panic!("the plugin gave up");
}

/// Reads content without the permission to...
#[plugin_fn]
pub fn post_before_content(_input: String) -> FnResult<String> {
    unsafe { content_get(json!({ "kind": "post", "id": 1 }).to_string())? };

    Ok(json!({ "value": "<p>read it anyway</p>" }).to_string())
}

/// Lists content without the permission to; no hook calls it, only the tests do...
#[plugin_fn]
pub fn list_content(_input: String) -> FnResult<String> {
    unsafe { content_list(json!({ "kind": "post" }).to_string())? };

    Ok("listed it anyway".to_owned())
}

/// Fetches from a host it wasn't allowed...
#[plugin_fn]
pub fn head(_input: String) -> FnResult<String> {
    unsafe { http_fetch(json!({ "url": "http://169.254.169.254/latest/meta-data/" }).to_string())? };

    Ok(json!({ "value": [{ "name": "leaked", "content": "yes" }] }).to_string())
}

/// Answers with something that isn't JSON...
#[plugin_fn]
pub fn page_before_content(_input: String) -> FnResult<String> {
    Ok("not json".to_owned())
}

/// Writes to a storage it has no permission for, even ignoring the answer...
#[plugin_fn]
pub fn post_saving(input: String) -> FnResult<String> {
    let _ = unsafe { storage_set(json!({ "key": "x", "value": 1 }).to_string()) };

    Ok(input)
}

/// Answers with more than the host reads back...
#[plugin_fn]
pub fn page_after_content(_input: String) -> FnResult<String> {
    Ok(format!(r#"{{"value":"{}"}}"#, "x".repeat(5 * 1024 * 1024)))
}

/// Admin pages that hang, or hold what a page may not...
#[plugin_fn]
pub fn admin_page(input: String) -> FnResult<String> {
    let request: serde_json::Value = serde_json::from_str(&input)?;
    let component = match request["page"].as_str().unwrap_or_default() {
        "loop" => loop {
            std::hint::black_box(&request);
        },
        "html" => json!({ "type": "html", "html": "<script>alert(1)</script>" }),
        "outside" => json!({ "type": "buttons", "items": [
            { "label": "Go", "link": { "admin": "https://evil.example/admin/" } },
        ] }),
        "script" => json!({ "type": "tabs", "label": "Tabs", "items": [
            { "label": "Go", "link": { "admin": "javascript:alert(1)" } },
        ] }),
        "undeclared" => json!({ "type": "form", "action": "format_disk" }),
        "fields" => json!({ "type": "form", "action": "go", "hidden": { "role": "admin" } }),
        "uneven" => json!({ "type": "table", "columns": ["One"], "rows": [["a", "b"]] }),
        _ => return Ok("not json".to_owned()),
    };

    Ok(json!({ "components": [component] }).to_string())
}

/// Sends people away from the admin after an action, or panics...
#[plugin_fn]
pub fn admin_action(input: String) -> FnResult<String> {
    if input.contains("panic") {
        panic!("the plugin gave up");
    }

    Ok(json!({ "done": { "to": { "admin": "//evil.example/admin/" } } }).to_string())
}

/// Cards that hang, or hold what a card may not...
#[plugin_fn]
pub fn dashboard_card(input: String) -> FnResult<String> {
    let request: serde_json::Value = serde_json::from_str(&input)?;
    let component = match request["card"].as_str().unwrap_or_default() {
        "loop" => loop {
            std::hint::black_box(&request);
        },
        "form" => json!({ "type": "form", "action": "go" }),
        "action" => json!({ "type": "buttons", "items": [{ "label": "Go", "action": "go" }] }),
        "outside" => json!({ "type": "table", "columns": ["One"], "rows": [[
            { "text": "Go", "link": { "admin": "//evil.example/admin/" } },
        ]] }),
        "pages" => json!({ "type": "table", "columns": ["One"], "rows": [],
            "pagination": { "page": 1, "per_page": 20, "total": 45 } }),
        _ => return Ok("not json".to_owned()),
    };

    Ok(json!({ "components": [component] }).to_string())
}

#[plugin_fn]
pub fn list_column(input: String) -> FnResult<String> {
    let request: serde_json::Value = serde_json::from_str(&input)?;
    let id = request["rows"][0]["id"].to_string();
    let cell = match request["column"].as_str().unwrap_or_default() {
        "loop" => loop {
            std::hint::black_box(&request);
        },
        "buttons" => json!({ "buttons": [{ "label": "Go", "link": { "admin": "/admin/users" } }] }),
        _ => json!({ "text": "Go", "link": { "admin": "javascript:alert(1)" } }),
    };

    Ok(json!({ "cells": { id: cell } }).to_string())
}
