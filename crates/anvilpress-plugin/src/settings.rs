//! The plugin's settings, as an admin saved them.

use anvilpress_plugin_api::host::KeyRequest;
use serde::de::DeserializeOwned;

use crate::{Result, host};

/// A setting's value; `None` when it isn't set...
pub fn get<T: DeserializeOwned>(key: &str) -> Result<Option<T>> {
    host::call(host::setting_get, &KeyRequest { key: key.to_owned() })
}
