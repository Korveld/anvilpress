//! Messages in AnvilPress's log, under the plugin's slug. Logging never fails a handler.

use anvilpress_plugin_api::host::{Level, LogRequest};

use crate::host;

fn write(level: Level, message: impl Into<String>) {
    let request = LogRequest {
        level,
        message: message.into(),
    };
    let _ = host::call::<serde_json::Value>(host::log, &request);
}

pub fn debug(message: impl Into<String>) {
    write(Level::Debug, message);
}

pub fn info(message: impl Into<String>) {
    write(Level::Info, message);
}

pub fn warn(message: impl Into<String>) {
    write(Level::Warn, message);
}

pub fn error(message: impl Into<String>) {
    write(Level::Error, message);
}
