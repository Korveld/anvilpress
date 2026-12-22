//! Running a plugin's WebAssembly with Extism: compiled when it's loaded, and again when more calls run at the same
//! time than ever before (up to `MAX_INSTANCES`), each call under a time limit and each instance under a memory limit.
//! An instance a call failed on (a trap, a timeout, running out of memory) is dropped rather than reused, since its
//! memory may be in any state.
//!
//! Calls are synchronous, so they run on the blocking thread pool (`task::spawn_blocking`), which keeps the
//! application's context: host functions that need the database or the HTTP client run their async work there
//! with `block_on`.

use std::pin::pin;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::{Duration, Instant};

use extism::{
    CancelHandle, CurrentPlugin, Function, Manifest as ExtismManifest, PTR, Plugin, PluginBuilder, UserData, Val, Wasm,
};
use serde_json::{Map, Value, json};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};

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

/// A plugin's module, and the engines its calls run on. A call that runs out of time interrupts everything on its
/// Wasmtime engine, so each call that runs at the same time as others has an engine of its own.
pub struct Runtime {
    wasm: Vec<u8>,
    identity: Arc<Identity>,
    limits: Limits,
    idle: Mutex<Vec<Engine>>,
    /// One for each engine there may be: whoever holds a permit finds an engine in `idle`, or may compile one...
    permits: Arc<Semaphore>,
}

/// The module compiled for one engine, and its instance while no call has failed on it...
struct Engine {
    compiled: extism::CompiledPlugin,
    instance: Option<Plugin>,
}

impl Engine {
    fn compile(wasm: &[u8], identity: &Arc<Identity>, limits: Limits) -> Result<Self, String> {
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
        let instance = Plugin::new_from_compiled(&compiled).map_err(|error| error.to_string())?;

        Ok(Self {
            compiled,
            instance: Some(instance),
        })
    }

    /// Its instance, which goes back into `instance` only after a call that succeeded...
    fn take_instance(&mut self) -> Result<Plugin, String> {
        match self.instance.take() {
            Some(instance) => Ok(instance),
            None => Plugin::new_from_compiled(&self.compiled).map_err(|error| error.to_string()),
        }
    }
}

/// An engine in use. Dropped, it's free again, whatever became of the call: a panic, or a request that went away...
struct Lease {
    runtime: Arc<Runtime>,
    engine: Option<Engine>,
    /// Released after the engine is back, since fields are dropped after `drop`...
    _permit: OwnedSemaphorePermit,
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(engine) = self.engine.take() {
            self.runtime.idle().push(engine);
        }
    }
}

impl Runtime {
    /// Compiles `wasm` with the host functions; fails on anything that isn't a module Extism can run, or one that
    /// imports what the host doesn't offer...
    pub fn compile(wasm: Vec<u8>, identity: &Arc<Identity>, limits: Limits) -> Result<Self, String> {
        let first = Engine::compile(&wasm, identity, limits)?;

        Ok(Self {
            wasm,
            identity: Arc::clone(identity),
            limits,
            idle: Mutex::new(vec![first]),
            permits: Arc::new(Semaphore::new(MAX_INSTANCES)),
        })
    }

    /// Whether the module exports `function`; asked when the plugin is loaded, before any call...
    pub fn exports(&self, function: &str) -> bool {
        self.idle()
            .first()
            .and_then(|engine| engine.instance.as_ref())
            .is_some_and(|instance| instance.function_exists(function))
    }

    /// Calls `function` with `input` and returns its output; the whole call, waiting for a free engine included,
    /// gets the plugin's time limit...
    pub async fn call(self: &Arc<Self>, function: &str, input: Vec<u8>) -> Result<Vec<u8>, String> {
        let deadline = Instant::now() + self.limits.timeout;
        let permit = tokio::time::timeout_at(deadline.into(), Arc::clone(&self.permits).acquire_owned())
            .await
            .map_err(|_| "every instance of the plugin is busy".to_owned())?
            .map_err(|error| error.to_string())?;
        let mut lease = Lease {
            runtime: Arc::clone(self),
            engine: self.idle().pop(),
            _permit: permit,
        };

        let function = function.to_owned();
        let (starting, started) = oneshot::channel();
        let mut call = pin!(laravel::task::spawn_blocking(move || {
            let result = lease.run(&function, &input, deadline, starting);

            (lease, result)
        }));

        // Extism counts its time limit from the start of the function, so what's left of this call's is kept here...
        let out_of_time = async {
            let Ok((handle, deadline)) = started.await else {
                return std::future::pending().await;
            };
            tokio::time::sleep_until(deadline.into()).await;
            // Again until the call ends: Extism ignores it while the instance is still being prepared...
            loop {
                let _ = handle.cancel();
                tokio::time::sleep(CANCEL_INTERVAL).await;
            }
        };
        let finished = tokio::select! {
            finished = &mut call => finished,
            () = out_of_time => unreachable!("it goes on until the call ends"),
        };
        // The lease ends only now, so that cancelling this call can't reach the engine's next one...
        let (_lease, result) = finished.map_err(|error| error.to_string())?;

        result
    }

    fn idle(&self) -> MutexGuard<'_, Vec<Engine>> {
        self.idle.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Lease {
    /// Runs the call on this thread; `starting` gets what cancels it, and when to...
    fn run(
        &mut self,
        function: &str,
        input: &[u8],
        mut deadline: Instant,
        starting: oneshot::Sender<(CancelHandle, Instant)>,
    ) -> Result<Vec<u8>, String> {
        let engine = match &mut self.engine {
            Some(engine) => engine,
            none => {
                // The plugin's time doesn't pay for this; the engine stays for the calls to come...
                let compiling = Instant::now();
                let runtime = &self.runtime;
                let engine = Engine::compile(&runtime.wasm, &runtime.identity, runtime.limits)?;
                deadline += compiling.elapsed();
                none.insert(engine)
            }
        };
        let mut instance = engine.take_instance()?;
        if Instant::now() >= deadline {
            engine.instance = Some(instance);
            return Err("timeout".to_owned());
        }

        // Nobody listens when the request is gone; Extism's own time limit still ends the call...
        let _ = starting.send((instance.cancel_handle(), deadline));
        let output = instance
            .call_with_host_context::<&[u8], &[u8], _>(function, input, CallContext { deadline })
            .map(<[u8]>::to_vec)
            .map_err(|error| error.root_cause().to_string())?;
        if output.len() > MAX_OUTPUT_BYTES {
            return Err(format!(
                "the plugin answered with {} bytes, more than the host reads",
                output.len()
            ));
        }
        engine.instance = Some(instance);

        Ok(output)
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
