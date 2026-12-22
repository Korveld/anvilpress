//! The plugin's own key-value storage: up to 1,000 keys of up to 191 characters, each holding up to 64 KB of JSON.
//! Needs `storage = true` in the manifest.

use anvilpress_plugin_api::host::{KeyRequest, StoreRequest};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{Result, host};

/// The value under `key`; `None` when there is none...
pub fn get<T: DeserializeOwned>(key: &str) -> Result<Option<T>> {
    host::call(host::storage_get, &KeyRequest { key: key.to_owned() })
}

pub fn set(key: &str, value: &impl Serialize) -> Result<()> {
    let request = StoreRequest {
        key: key.to_owned(),
        value: serde_json::to_value(value)?,
    };

    host::call::<serde_json::Value>(host::storage_set, &request).map(drop)
}

pub fn delete(key: &str) -> Result<()> {
    host::call::<serde_json::Value>(host::storage_delete, &KeyRequest { key: key.to_owned() }).map(drop)
}
