//! The host functions AnvilPress offers plugins, and calling them with typed requests...

use anvilpress_plugin_api::host::Answer;
use extism_pdk::host_fn;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{Error, Result};

#[host_fn]
extern "ExtismHost" {
    pub fn log(input: String) -> String;
    pub fn setting_get(input: String) -> String;
    pub fn content_get(input: String) -> String;
    pub fn content_list(input: String) -> String;
    pub fn storage_get(input: String) -> String;
    pub fn storage_set(input: String) -> String;
    pub fn storage_delete(input: String) -> String;
    pub fn http_fetch(input: String) -> String;
    pub fn now(input: String) -> String;
}

pub type HostFunction = unsafe fn(String) -> Result<String>;

/// Sends `request` to a host function and returns its answer; an `{"error": …}` answer is an error...
pub fn call<T: DeserializeOwned>(function: HostFunction, request: &impl Serialize) -> Result<T> {
    // SAFETY: host functions take and return memory handles the PDK manages; AnvilPress's answer is JSON text...
    let answer = unsafe { function(serde_json::to_string(request)?)? };

    match serde_json::from_str::<Answer<T>>(&answer)? {
        Answer::Ok(value) => Ok(value),
        Answer::Error(message) => Err(Error::msg(message)),
    }
}
