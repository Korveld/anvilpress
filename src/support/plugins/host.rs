//! The host functions: what a plugin may ask AnvilPress for while it runs. Each takes one JSON value and answers
//! `{"ok": …}` or `{"error": …}`; asking for what the manifest didn't declare (and an admin didn't confirm) traps
//! the plugin's call instead. They are a public interface (`docs/plugins.md`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use extism::Function;
use laravel::http::client::{Client, reqwest};
use laravel::model::{create, update};
use serde::Deserialize;
use serde_json::{Value, json};

use super::runtime::{HostError, Identity, host_function};
use crate::models::{Page, PluginData, Post};
use crate::support::hooks::catalog::{Entry, Kind};

/// A request to a host function is read only up to this size...
pub const MAX_INPUT_BYTES: usize = 1024 * 1024;

const MAX_LOG_MESSAGE: usize = 1_000;
const MAX_KEY_LENGTH: usize = 191;
const MAX_STORED_BYTES: usize = 64 * 1024;
const MAX_STORED_KEYS: u64 = 1_000;
const MAX_HTTP_BODY: usize = 1024 * 1024;
const MAX_HTTP_WAIT: Duration = Duration::from_secs(10);

pub fn functions(identity: &Arc<Identity>) -> Vec<Function> {
    vec![
        host_function("log", identity, log),
        host_function("setting_get", identity, setting_get),
        host_function("content_get", identity, content_get),
        host_function("storage_get", identity, storage_get),
        host_function("storage_set", identity, storage_set),
        host_function("storage_delete", identity, storage_delete),
        host_function("http_fetch", identity, http_fetch),
    ]
}

/// Runs async work (the database, the HTTP client) from a host function, which runs on a blocking thread inside the
/// application's context...
fn block_on<T>(work: impl Future<Output = laravel::Result<T>>) -> Result<T, HostError> {
    let runtime = tokio::runtime::Handle::try_current().map_err(|error| HostError::Failed(error.to_string()))?;

    runtime
        .block_on(work)
        .map_err(|error| HostError::Failed(error.to_string()))
}

fn parse<T: for<'de> Deserialize<'de>>(input: Value) -> Result<T, HostError> {
    serde_json::from_value(input).map_err(|error| HostError::Denied(format!("malformed request: {error}")))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

#[derive(Deserialize)]
struct LogRequest {
    level: Level,
    message: String,
}

fn log(identity: &Identity, _: Instant, input: Value) -> Result<Value, HostError> {
    let LogRequest { level, message } = parse(input)?;
    let message: String = message.chars().take(MAX_LOG_MESSAGE).collect();
    let plugin = identity.slug.as_str();

    match level {
        Level::Debug => tracing::debug!(plugin, "{message}"),
        Level::Info => tracing::info!(plugin, "{message}"),
        Level::Warn => tracing::warn!(plugin, "{message}"),
        Level::Error => tracing::error!(plugin, "{message}"),
    }

    Ok(Value::Null)
}

#[derive(Deserialize)]
struct KeyRequest {
    key: String,
}

fn setting_get(identity: &Identity, _: Instant, input: Value) -> Result<Value, HostError> {
    let KeyRequest { key } = parse(input)?;
    let settings = identity
        .settings
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    Ok(settings.get(&key).cloned().unwrap_or(Value::Null))
}

#[derive(Deserialize)]
struct ContentRequest {
    kind: Kind,
    id: Option<u64>,
    slug: Option<String>,
}

/// A published post or page by id (or a post by slug), as hooks see entries; `null` when the site doesn't show it...
fn content_get(identity: &Identity, _: Instant, input: Value) -> Result<Value, HostError> {
    if !identity.permissions.reads_content() {
        return Err(HostError::Denied(
            "the plugin may not read content (content = [\"read\"])".to_owned(),
        ));
    }
    let request: ContentRequest = parse(input)?;

    let entry = block_on(async {
        match (request.kind, request.id, request.slug) {
            (Kind::Post, Some(id), _) => match Post::query()
                .filter(Post::id.eq(id) & Post::published())
                .first()
                .await?
            {
                Some(post) => Ok(Some(Entry::of_post(&post)?)),
                None => Ok(None),
            },
            (Kind::Post, None, Some(slug)) => match Post::query()
                .filter(Post::slug.eq(slug) & Post::published())
                .first()
                .await?
            {
                Some(post) => Ok(Some(Entry::of_post(&post)?)),
                None => Ok(None),
            },
            (Kind::Page, Some(id), _) => match Page::query()
                .filter(Page::id.eq(id) & Page::published())
                .first()
                .await?
            {
                Some(page) => Ok(Some(Entry::of_page(&page).await?)),
                None => Ok(None),
            },
            _ => Ok(None),
        }
    })?;

    // A page under an unpublished parent isn't on the site either...
    let entry = entry.filter(|entry| entry.url.is_some());

    serde_json::to_value(entry).map_err(|error| HostError::Failed(error.to_string()))
}

fn may_store(identity: &Identity, key: &str) -> Result<(), HostError> {
    if !identity.permissions.storage {
        return Err(HostError::Denied(
            "the plugin has no storage (storage = true)".to_owned(),
        ));
    }
    if key.is_empty() || key.chars().count() > MAX_KEY_LENGTH {
        return Err(HostError::Failed(format!("a key is 1 to {MAX_KEY_LENGTH} characters")));
    }

    Ok(())
}

fn storage_get(identity: &Identity, _: Instant, input: Value) -> Result<Value, HostError> {
    let KeyRequest { key } = parse(input)?;
    may_store(identity, &key)?;

    let stored = block_on(
        PluginData::query()
            .filter(PluginData::plugin.eq(&identity.slug) & PluginData::key.eq(&key))
            .first(),
    )?;

    Ok(stored.map(|data| data.value).unwrap_or(Value::Null))
}

#[derive(Deserialize)]
struct StoreRequest {
    key: String,
    value: Value,
}

fn storage_set(identity: &Identity, _: Instant, input: Value) -> Result<Value, HostError> {
    let StoreRequest { key, value } = parse(input)?;
    may_store(identity, &key)?;
    if value.to_string().len() > MAX_STORED_BYTES {
        return Err(HostError::Failed(format!(
            "a value is at most {MAX_STORED_BYTES} bytes of JSON"
        )));
    }

    block_on(async {
        let existing = PluginData::query()
            .filter(PluginData::plugin.eq(&identity.slug) & PluginData::key.eq(&key))
            .first()
            .await?;
        match existing {
            Some(mut data) => update!(data { value: &value }).await,
            None => {
                let count = PluginData::query()
                    .filter(PluginData::plugin.eq(&identity.slug))
                    .count()
                    .await?;
                if count >= MAX_STORED_KEYS {
                    return Err(laravel::Error::msg(format!(
                        "a plugin keeps at most {MAX_STORED_KEYS} keys"
                    )));
                }
                create!(PluginData {
                    plugin: &identity.slug,
                    key: &key,
                    value: &value,
                })
                .await
                .map(drop)
            }
        }
    })?;

    Ok(Value::Null)
}

fn storage_delete(identity: &Identity, _: Instant, input: Value) -> Result<Value, HostError> {
    let KeyRequest { key } = parse(input)?;
    may_store(identity, &key)?;

    block_on(async {
        if let Some(data) = PluginData::query()
            .filter(PluginData::plugin.eq(&identity.slug) & PluginData::key.eq(&key))
            .first()
            .await?
        {
            data.delete().await?;
        }
        Ok(())
    })?;

    Ok(Value::Null)
}

#[derive(Deserialize)]
struct FetchRequest {
    #[serde(default = "get")]
    method: String,
    url: String,
    #[serde(default)]
    headers: std::collections::BTreeMap<String, String>,
    body: Option<String>,
}

fn get() -> String {
    "GET".to_owned()
}

/// An HTTP request to a host the manifest allows. Redirects aren't followed: the plugin gets the `3xx` and its
/// `Location`, and a request to wherever that points is checked like any other.
fn http_fetch(identity: &Identity, deadline: Instant, input: Value) -> Result<Value, HostError> {
    let request: FetchRequest = parse(input)?;

    let url =
        reqwest::Url::parse(&request.url).map_err(|error| HostError::Failed(format!("not an address: {error}")))?;
    if !matches!(url.scheme(), "https" | "http") {
        return Err(HostError::Denied(format!("{} requests aren't allowed", url.scheme())));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(HostError::Denied(
            "addresses with credentials aren't allowed".to_owned(),
        ));
    }
    // Addresses are refused: a plugin is allowed host names, and an admin confirmed which...
    let Some(host) = url.domain().map(str::to_ascii_lowercase) else {
        return Err(HostError::Denied(format!("requests to {url} aren't allowed")));
    };
    if !identity.permissions.allows_host(&host) {
        return Err(HostError::Denied(format!("the plugin may not send requests to {host}")));
    }
    let method = reqwest::Method::from_bytes(request.method.to_ascii_uppercase().as_bytes())
        .ok()
        .filter(|method| {
            [
                reqwest::Method::GET,
                reqwest::Method::HEAD,
                reqwest::Method::POST,
                reqwest::Method::PUT,
                reqwest::Method::PATCH,
                reqwest::Method::DELETE,
            ]
            .contains(method)
        })
        .ok_or_else(|| HostError::Failed(format!("{} isn't a method plugins may use", request.method)))?;
    if request.body.as_ref().is_some_and(|body| body.len() > MAX_HTTP_BODY) {
        return Err(HostError::Failed(format!(
            "a request body is at most {MAX_HTTP_BODY} bytes"
        )));
    }
    let wait = deadline.saturating_duration_since(Instant::now()).min(MAX_HTTP_WAIT);
    if wait.is_zero() {
        return Err(HostError::Failed("the call is out of time".to_owned()));
    }

    let response = block_on(async {
        let mut pending = Client::new()
            .request(method, url.as_str())
            .configure_transport(|transport| transport.redirect(reqwest::redirect::Policy::none()))
            .timeout(wait);
        for (name, value) in &request.headers {
            pending = pending.header(name, value);
        }
        if let Some(body) = request.body {
            let content_type = request
                .headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
                .map_or("text/plain", |(_, value)| value.as_str());
            pending = pending.body(body, content_type);
        }
        Ok(pending.await?)
    })?;

    if response.bytes().len() > MAX_HTTP_BODY {
        return Err(HostError::Failed(format!("the response is over {MAX_HTTP_BODY} bytes")));
    }
    let headers: serde_json::Map<String, Value> = response
        .headers()
        .iter()
        .filter_map(|(name, value)| Some((name.as_str().to_owned(), Value::from(value.to_str().ok()?))))
        .collect();

    Ok(json!({
        "status": response.status().as_u16(),
        "headers": headers,
        "body": response.text(),
    }))
}
