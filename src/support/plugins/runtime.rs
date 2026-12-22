//! Running a plugin's WebAssembly with Extism: compiled once, instantiated as calls need it, each call under a time
//! limit and each instance under a memory limit. An instance a call failed on (a trap, a timeout, running out of
//! memory) is dropped rather than reused, since its memory may be in any state.
//!
//! Calls are synchronous, so they run on the blocking thread pool (`task::spawn_blocking`), which keeps the
//! application's context: host functions that need the database or the HTTP client run their async work there
//! with `block_on`.

use std::pin::pin;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use extism::{CurrentPlugin, Function, Manifest as ExtismManifest, PTR, Plugin, PluginBuilder, UserData, Val, Wasm};
use serde_json::{Map, Value, json};
use tokio::sync::{Semaphore, oneshot};

use super::host;
use super::manifest::{Panel, Permissions};

/// Instances of one plugin that may run at the same time; calls beyond wait for one to finish...
const MAX_INSTANCES: usize = 4;

/// How often a call that's out of time is told to stop, until it does...
const CANCEL_INTERVAL: Duration = Duration::from_millis(5);

/// A plugin's answer is read back only up to this size...
pub const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;

/// How far one plugin may go...
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub timeout: Duration,
    pub memory_bytes: u64,
    pub max_failures: u32,
}

impl Limits {
    pub fn from_config(config: &crate::config::plugins::Plugins) -> Self {
        Self {
            timeout: Duration::from_millis(config.timeout_ms.max(1)),
            memory_bytes: u64::from(config.memory_mb.max(1)) * 1024 * 1024,
            max_failures: config.max_failures.max(1),
        }
    }
}

/// What host functions know about the plugin calling them...
pub struct Identity {
    pub slug: String,
    pub permissions: Permissions,
    /// Its panels in the editor, whose fields are the metadata it may read...
    pub panels: Vec<Panel>,
    /// The plugin's settings, as an admin saved them; replaced while it runs...
    pub settings: RwLock<Map<String, Value>>,
}

/// What host functions know about the call in progress...
pub struct CallContext {
    pub deadline: Instant,
}

/// A plugin's compiled module and its idle instances...
pub struct Runtime {
    compiled: extism::CompiledPlugin,
    idle: Mutex<Vec<Plugin>>,
    permits: Semaphore,
    timeout: Duration,
}

impl Runtime {
    /// Compiles `wasm` with the host functions; fails on anything that isn't a module Extism can run, or one that
    /// imports what the host doesn't offer...
    pub fn compile(wasm: Vec<u8>, identity: &Arc<Identity>, limits: Limits) -> Result<Self, String> {
        let pages = u32::try_from(limits.memory_bytes / 65_536).unwrap_or(u32::MAX).max(1);
        let manifest = ExtismManifest::new([Wasm::data(wasm)])
            .with_memory_max(pages)
            .with_timeout(limits.timeout);
        let builder = PluginBuilder::new(manifest)
            .with_wasi(false)
            .with_cache_disabled()
            .with_functions(host::functions(identity));
        let compiled = builder.compile().map_err(|error| error.to_string())?;

        // Instantiating once finds missing imports now rather than on the first call...
        let first = Plugin::new_from_compiled(&compiled).map_err(|error| error.to_string())?;

        Ok(Self {
            compiled,
            idle: Mutex::new(vec![first]),
            permits: Semaphore::new(MAX_INSTANCES),
            timeout: limits.timeout,
        })
    }

    pub fn exports(&self, function: &str) -> bool {
        self.checkout().is_ok_and(|plugin| {
            let found = plugin.function_exists(function);
            self.give_back(plugin);
            found
        })
    }

    /// Calls `function` with `input` and returns its output; the whole call, waiting for a free instance included,
    /// gets the plugin's time limit...
    pub async fn call(self: &Arc<Self>, function: &str, input: Vec<u8>) -> Result<Vec<u8>, String> {
        let deadline = Instant::now() + self.timeout;
        let _permit = tokio::time::timeout(self.timeout, self.permits.acquire())
            .await
            .map_err(|_| "every instance of the plugin is busy".to_owned())?
            .map_err(|error| error.to_string())?;

        let runtime = Arc::clone(self);
        let function = function.to_owned();
        let (starting, started) = oneshot::channel();
        let mut call = pin!(laravel::task::spawn_blocking(move || {
            let mut plugin = runtime.checkout()?;
            if Instant::now() >= deadline {
                return Err("timeout".to_owned());
            }
            // Nobody listens when the request is gone; Extism's own time limit still ends the call...
            let _ = starting.send(plugin.cancel_handle());
            let output = plugin
                .call_with_host_context::<&[u8], &[u8], _>(&function, &input, CallContext { deadline })
                .map(<[u8]>::to_vec)
                .map_err(|error| error.root_cause().to_string())?;

            Ok((plugin, output))
        }));

        // Extism counts its time limit from the start of the function, so what's left of this call's is kept here...
        let finished = tokio::select! {
            finished = &mut call => finished,
            () = tokio::time::sleep_until(deadline.into()) => {
                let handle = started.await.ok();
                loop {
                    // Again until the call ends: Extism ignores it while the instance is still being prepared...
                    if let Some(handle) = &handle {
                        let _ = handle.cancel();
                    }
                    tokio::select! {
                        finished = &mut call => break finished,
                        () = tokio::time::sleep(CANCEL_INTERVAL) => {}
                    }
                }
            }
        };
        let (plugin, output) = finished.map_err(|error| error.to_string())??;

        if output.len() > MAX_OUTPUT_BYTES {
            return Err(format!(
                "the plugin answered with {} bytes, more than the host reads",
                output.len()
            ));
        }
        // Only now, so that cancelling this call can't reach the instance's next one...
        self.give_back(plugin);

        Ok(output)
    }

    fn checkout(&self) -> Result<Plugin, String> {
        let idle = self.idle.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).pop();
        match idle {
            Some(plugin) => Ok(plugin),
            None => Plugin::new_from_compiled(&self.compiled).map_err(|error| error.to_string()),
        }
    }

    fn give_back(&self, plugin: Plugin) {
        self.idle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(plugin);
    }
}

/// Why a host function didn't answer: `Denied` traps the plugin's call (it asked for what it may not have), `Failed`
/// is an answer the plugin can handle (`{"error": …}`)...
pub enum HostError {
    Denied(String),
    Failed(String),
}

pub type HostBody = fn(&Identity, Instant, Value) -> Result<Value, HostError>;

/// Host functions take one JSON value and answer `{"ok": …}` or `{"error": …}`...
pub fn host_function(name: &'static str, identity: &Arc<Identity>, body: HostBody) -> Function {
    Function::new(
        name,
        [PTR],
        [PTR],
        UserData::new(Arc::clone(identity)),
        move |plugin: &mut CurrentPlugin, inputs: &[Val], outputs: &mut [Val], data: UserData<Arc<Identity>>| {
            let input: &[u8] = plugin.memory_get_val(&inputs[0])?;
            if input.len() > host::MAX_INPUT_BYTES {
                anyhow_error(format!("{name}: the request is too large"))?;
            }
            let input: Value =
                serde_json::from_slice(input).map_err(|error| extism::Error::msg(format!("{name}: {error}")))?;
            let identity = Arc::clone(&*data.get()?.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
            let deadline = plugin
                .host_context::<CallContext>()
                .map(|context| context.deadline)
                .unwrap_or_else(|_| Instant::now());

            let answer = match body(&identity, deadline, input) {
                Ok(value) => json!({ "ok": value }),
                Err(HostError::Failed(message)) => json!({ "error": message }),
                Err(HostError::Denied(message)) => return anyhow_error(format!("{name}: {message}")),
            };

            let handle = plugin.memory_new(answer.to_string())?;
            outputs[0] = plugin.memory_to_val(handle);
            Ok(())
        },
    )
}

fn anyhow_error(message: String) -> Result<(), extism::Error> {
    Err(extism::Error::msg(message))
}
