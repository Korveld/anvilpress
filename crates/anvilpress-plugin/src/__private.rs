//! What the export macros expand to. Not a public interface: use `filter!` and `action!`.

use std::collections::BTreeMap;

use anvilpress_plugin_api::admin::{ActionReply, ActionRequest};
use anvilpress_plugin_api::{Action, ActionInput, Filter, FilterInput, Rejection, Rendered, Reply};

use crate::{Error, Result};

/// A `post.saving`, `page.saving` or admin action handler's refusal, carried as its error...
#[derive(Debug)]
pub struct Rejected(pub Rejection);

impl std::fmt::Display for Rejected {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "refused: {} ({})", self.0.message, self.0.field)
    }
}

impl std::error::Error for Rejected {}

pub fn filter<H: Filter>(handler: impl FnOnce(H::Value, H::Context) -> Result<H::Value>) -> i32 {
    finish((|| {
        let input: Vec<u8> = extism_pdk::input()?;
        let FilterInput { value, context } = serde_json::from_slice::<FilterInput<H::Value, H::Context>>(&input)?;
        let reply = match handler(value, context) {
            Ok(value) => Reply::Value(value),
            Err(error) => match error.downcast::<Rejected>() {
                Ok(Rejected(rejection)) => Reply::Reject(rejection),
                Err(error) => return Err(error),
            },
        };

        Ok(serde_json::to_vec(&reply)?)
    })())
}

pub fn action<H: Action>(handler: impl FnOnce(H::Payload) -> Result<()>) -> i32 {
    finish((|| {
        let input: Vec<u8> = extism_pdk::input()?;
        let ActionInput { payload } = serde_json::from_slice::<ActionInput<H::Payload>>(&input)?;
        handler(payload)?;

        Ok(b"{}".to_vec())
    })())
}

pub fn render<R: serde::de::DeserializeOwned>(handler: impl FnOnce(R) -> Result<String>) -> i32 {
    answer(|request| {
        Ok(Rendered {
            html: handler(request)?,
        })
    })
}

pub fn admin_action(handler: impl FnOnce(ActionRequest) -> Result<ActionReply>) -> i32 {
    answer(|request| {
        handler(request).or_else(|error| {
            let Rejected(rejection) = error.downcast::<Rejected>()?;
            Ok(ActionReply::Errors(BTreeMap::from([(
                rejection.field,
                rejection.message,
            )])))
        })
    })
}

/// Reads a request, and answers with what the handler makes of it...
pub fn answer<R: serde::de::DeserializeOwned, A: serde::Serialize>(handler: impl FnOnce(R) -> Result<A>) -> i32 {
    finish((|| {
        let input: Vec<u8> = extism_pdk::input()?;
        let request = serde_json::from_slice::<R>(&input)?;

        Ok(serde_json::to_vec(&handler(request)?)?)
    })())
}

/// Hands the answer, or the error, to AnvilPress...
fn finish(outcome: Result<Vec<u8>>) -> i32 {
    let failure = match outcome {
        Ok(answer) => match extism_pdk::output(answer) {
            Ok(()) => return 0,
            Err(error) => error,
        },
        Err(error) => error,
    };

    fail(&failure)
}

fn fail(error: &Error) -> i32 {
    if let Ok(message) = extism_pdk::Memory::from_bytes(format!("{error:#}")) {
        // SAFETY: the memory holds the message and stays allocated for the host to read it...
        unsafe { extism_pdk::extism::error_set(message.offset()) };
    }

    1
}
