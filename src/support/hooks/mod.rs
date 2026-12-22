//! Hooks: the places where plugins, and the core itself, change what AnvilPress does without changing its code, as
//! WordPress's actions and filters. An action tells its handlers that something happened; a filter passes a value
//! through its handlers, each of which returns it, changed or not.
//!
//! Handlers take and return JSON, the shape a WebAssembly plugin sees: a filter's handler gets
//! `{"value": …, "context": …}` and answers `{"value": …}`, or `{"reject": {"field": …, "message": …}}` where the
//! filter lets it refuse a save; an action's handler gets `{"payload": …}` and answers `{}`. Handlers run in order of
//! priority (lower first, 10 by default), then in the order they were added. A handler that fails, or answers what
//! its hook doesn't accept, is skipped and logged: it never breaks the request.
//!
//! The hooks themselves, with their values and contexts, are in [`catalog`]: they are a public interface, so a name
//! or a shape changes only with [`API_VERSION`].

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, RwLock};

use anvilpress_plugin_api::{ActionInput, FilterInput};
use laravel::head::{self, Head, Link};
use laravel::validation::invalid;
use laravel::view::minijinja::{State, Value as TemplateValue};
use serde_json::{Value, json};

pub mod catalog;

use catalog::{ContentRender, Entry, Excerpting, HeadMeta, Meta, PostExcerpt, PublicPage, Rendering};

use crate::models::Post;
use crate::models::shorten;
use crate::support::blocks::{self, Document};
use crate::support::plugins::content;

pub use anvilpress_plugin_api::{API_VERSION, Action, Filter, Rejection};

/// What a filter's handler answers, as JSON...
pub type Reply = anvilpress_plugin_api::Reply<Value>;

/// The priority of a handler that doesn't ask for another...
pub const DEFAULT_PRIORITY: i32 = 10;

/// The template variable that carries a page's slot output to `hook(...)`...
pub const SLOTS: &str = "__hook_slots";

/// The place for the scripts of the plugins a page uses: `{{ hook("scripts") }}` before `</body>`...
pub const SCRIPTS: &str = "scripts";

pub type HandlerFuture = Pin<Box<dyn Future<Output = Result<Reply, String>> + Send>>;
pub type Handler = Arc<dyn Fn(Value) -> HandlerFuture + Send + Sync>;

/// Why a native handler didn't return a value...
#[derive(Debug)]
pub enum HookError {
    Rejected(Rejection),
    Failed(String),
}

impl From<String> for HookError {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

impl From<&str> for HookError {
    fn from(message: &str) -> Self {
        Self::Failed(message.to_owned())
    }
}

/// What the core asks of a filter's handlers, beyond the shape of the value...
pub trait FilterRules: Filter {
    /// Whether handlers may refuse the save the value belongs to, and the fields a refusal may name (the first one
    /// when it names another)...
    const REJECTS_ON: &'static [&'static str] = &[];

    /// Checks and cleans a value a handler returned, as the core would check the same value from a form; a value it
    /// refuses is dropped, and the previous one goes on to the next handler...
    fn accept(_value: &mut Self::Value) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Clone)]
struct Registration {
    hook: &'static str,
    owner: Arc<str>,
    priority: i32,
    order: u64,
    handler: Handler,
}

/// Every handler of every hook, for the whole application. Plugins come and go while it runs, so handlers are added
/// and removed by their owner; a call works on the handlers there were when it started.
#[derive(Default)]
pub struct Hooks {
    registrations: RwLock<Vec<Registration>>,
    added: AtomicU64,
}

#[derive(Debug, thiserror::Error)]
#[error("there is no hook called {0}")]
pub struct UnknownHook(pub String);

impl Hooks {
    /// Adds a handler to the hook called `hook`, which must be one the catalog knows...
    pub fn add(&self, hook: &str, owner: &str, priority: i32, handler: Handler) -> Result<(), UnknownHook> {
        let hook = catalog::ACTIONS
            .iter()
            .chain(catalog::FILTERS)
            .copied()
            .find(|known| *known == hook)
            .ok_or_else(|| UnknownHook(hook.to_owned()))?;
        let order = self.added.fetch_add(1, Ordering::Relaxed);

        let mut registrations = self
            .registrations
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        registrations.push(Registration {
            hook,
            owner: Arc::from(owner),
            priority,
            order,
            handler,
        });
        registrations.sort_by_key(|registration| (registration.priority, registration.order));

        Ok(())
    }

    /// Adds a native handler to a filter...
    pub fn filter<F, H, Fut>(&self, owner: &str, priority: i32, handler: H)
    where
        F: Filter + 'static,
        H: Fn(F::Value, F::Context) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<F::Value, HookError>> + Send + 'static,
    {
        let handler = Arc::new(handler);
        let erased: Handler = Arc::new(move |input: Value| {
            let handler = Arc::clone(&handler);
            Box::pin(async move {
                let FilterInput { value, context } = serde_json::from_value::<FilterInput<F::Value, F::Context>>(input)
                    .map_err(|error| error.to_string())?;
                match handler(value, context).await {
                    Ok(value) => Ok(Reply::Value(
                        serde_json::to_value(value).map_err(|error| error.to_string())?,
                    )),
                    Err(HookError::Rejected(rejection)) => Ok(Reply::Reject(rejection)),
                    Err(HookError::Failed(message)) => Err(message),
                }
            })
        });

        self.add(F::NAME, owner, priority, erased)
            .expect("every filter type is in the catalog");
    }

    /// Adds a native handler to an action...
    pub fn action<A, H, Fut>(&self, owner: &str, priority: i32, handler: H)
    where
        A: Action + 'static,
        H: Fn(A::Payload) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), String>> + Send + 'static,
    {
        let handler = Arc::new(handler);
        let erased: Handler = Arc::new(move |input: Value| {
            let handler = Arc::clone(&handler);
            Box::pin(async move {
                let ActionInput { payload } =
                    serde_json::from_value::<ActionInput<A::Payload>>(input).map_err(|error| error.to_string())?;
                handler(payload).await?;

                Ok(Reply::Value(json!({})))
            })
        });

        self.add(A::NAME, owner, priority, erased)
            .expect("every action type is in the catalog");
    }

    /// Removes every handler `owner` added, as when a plugin is turned off...
    pub fn remove_owner(&self, owner: &str) {
        self.registrations
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|registration| &*registration.owner != owner);
    }

    /// Who added the hook's handlers, in the order they run...
    pub fn owners(&self, hook: &str) -> Vec<String> {
        self.handlers(hook)
            .into_iter()
            .map(|registration| registration.owner.to_string())
            .collect()
    }

    pub fn has(&self, hook: &str) -> bool {
        self.registrations
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .any(|registration| registration.hook == hook)
    }

    fn handlers(&self, hook: &str) -> Vec<Registration> {
        self.registrations
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .filter(|registration| registration.hook == hook)
            .cloned()
            .collect()
    }

    /// Passes `value` through the filter's handlers. A refusal becomes a validation error of the field it names.
    pub async fn apply<F: FilterRules>(&self, value: F::Value, context: &F::Context) -> laravel::Result<F::Value> {
        let handlers = self.handlers(F::NAME);
        if handlers.is_empty() {
            return Ok(value);
        }

        let context = serde_json::to_value(context)?;
        let mut current = serde_json::to_value(&value)?;
        let mut accepted = value;

        for registration in handlers {
            let input = json!({ "value": &current, "context": &context });
            match (registration.handler)(input).await {
                Ok(Reply::Value(returned)) => match serde_json::from_value::<F::Value>(returned) {
                    Ok(mut value) => match F::accept(&mut value) {
                        Ok(()) => {
                            current = serde_json::to_value(&value)?;
                            accepted = value;
                        }
                        Err(error) => skipped(&registration, F::NAME, &error),
                    },
                    Err(error) => skipped(&registration, F::NAME, &error.to_string()),
                },
                Ok(Reply::Reject(rejection)) if !F::REJECTS_ON.is_empty() => {
                    let field = if F::REJECTS_ON.contains(&rejection.field.as_str()) {
                        rejection.field
                    } else {
                        F::REJECTS_ON[0].to_owned()
                    };
                    invalid!(field.clone() => rejection.message);
                }
                Ok(Reply::Reject(_)) => skipped(&registration, F::NAME, "this filter can't refuse"),
                Err(error) => skipped(&registration, F::NAME, &error),
            }
        }

        Ok(accepted)
    }

    /// Tells the action's handlers; their failures are logged, never returned...
    pub async fn dispatch<A: Action>(&self, payload: &A::Payload) {
        let handlers = self.handlers(A::NAME);
        if handlers.is_empty() {
            return;
        }

        let input = match serde_json::to_value(payload) {
            Ok(payload) => json!({ "payload": payload }),
            Err(error) => {
                tracing::error!(hook = A::NAME, %error, "couldn't serialize an action's payload");
                return;
            }
        };

        for registration in handlers {
            if let Err(error) = (registration.handler)(input.clone()).await {
                skipped(&registration, A::NAME, &error);
            }
        }
    }
}

fn skipped(registration: &Registration, hook: &str, error: &str) {
    tracing::warn!(hook, owner = %registration.owner, error, "skipped a hook handler");
}

/// Passes `value` through a filter with the application's hooks...
pub async fn apply<F: FilterRules>(value: F::Value, context: &F::Context) -> laravel::Result<F::Value> {
    laravel::resolve::<Hooks>().await?.apply::<F>(value, context).await
}

/// Tells an action's handlers with the application's hooks...
pub async fn dispatch<A: Action>(payload: &A::Payload) -> laravel::Result<()> {
    laravel::resolve::<Hooks>().await?.dispatch::<A>(payload).await;

    Ok(())
}

/// HTML from handlers goes through `ammonia`, like a block's text: no scripts, styles, frames or handlers, links and
/// images only to safe addresses. Classes, ids and `data-` attributes stay, so a plugin's markup can be styled, linked
/// to and found by its script.
static HANDLER_HTML: LazyLock<ammonia::Builder<'static>> = LazyLock::new(|| {
    let mut builder = ammonia::Builder::default();
    builder
        .add_generic_attributes(["class", "id", "aria-label", "aria-hidden"])
        .add_generic_attribute_prefixes(["data-"])
        .add_tag_attributes("img", ["loading"]);
    builder
});

pub fn clean(html: &str) -> String {
    HANDLER_HTML.clean(html).to_string()
}

/// A filter of HTML: the handlers' result is cleaned, unless no handler is there to change it...
pub async fn apply_html<F>(html: String, context: &F::Context) -> laravel::Result<String>
where
    F: FilterRules<Value = String>,
{
    let hooks = laravel::resolve::<Hooks>().await?;
    if !hooks.has(F::NAME) {
        return Ok(html);
    }

    let filtered = hooks.apply::<F>(html.clone(), context).await?;
    Ok(if filtered == html { html } else { clean(&filtered) })
}

/// The output of a page's slots, cleaned, for its template's `hook(...)` calls...
#[derive(Debug, Default)]
pub struct Slots(BTreeMap<&'static str, String>);

impl Slots {
    pub fn insert(&mut self, name: &'static str, html: String) {
        if !html.is_empty() {
            self.0.insert(name, html);
        }
    }

    pub fn into_template_value(self) -> TemplateValue {
        TemplateValue::from_iter(
            self.0
                .into_iter()
                .map(|(name, html)| (name, TemplateValue::from_safe_string(html))),
        )
    }
}

/// `{{ hook("post.after_content") }}` in a theme: what the page's handler gathered for that slot, or nothing...
pub fn template_hook(state: &State, name: &str) -> TemplateValue {
    state
        .lookup(SLOTS)
        .and_then(|slots| slots.get_attr(name).ok())
        .filter(|html| !html.is_undefined() && !html.is_none())
        .unwrap_or_else(|| TemplateValue::from_safe_string(String::new()))
}

/// A document's HTML through `content.render`: the one way content reaches the site, the feed and the preview...
pub async fn render_content(document: &Document, rendering: &Rendering) -> laravel::Result<String> {
    let parts = content::render_parts(document, rendering).await?;
    let hooks = laravel::resolve::<Hooks>().await?;
    content::used_by_owners(&hooks.owners(ContentRender::NAME));

    apply_html::<ContentRender>(blocks::render_with(document, &parts), rendering).await
}

/// The slots around an entry's content, gathered only when a handler is there to fill them...
pub async fn content_slots<Before, After>(entry: impl AsyncFnOnce() -> laravel::Result<Entry>) -> laravel::Result<Slots>
where
    Before: FilterRules<Value = String, Context = Entry>,
    After: FilterRules<Value = String, Context = Entry>,
{
    let hooks = laravel::resolve::<Hooks>().await?;
    let mut slots = Slots::default();
    if hooks.has(Before::NAME) || hooks.has(After::NAME) {
        let entry = entry().await?;
        slots.insert(Before::NAME, apply_html::<Before>(String::new(), &entry).await?);
        slots.insert(After::NAME, apply_html::<After>(String::new(), &entry).await?);
        content::used_by_owners(&hooks.owners(Before::NAME));
        content::used_by_owners(&hooks.owners(After::NAME));
    }
    // The scripts of the plugins that showed something on the page, for `hook("scripts")` at the end of the layout...
    slots.insert(SCRIPTS, content::scripts().await?);

    Ok(slots)
}

/// A post's summary through `post.excerpt`, shortened again as the core shortens it...
pub async fn excerpt(post: &Post) -> laravel::Result<String> {
    let summary = post.summary();
    let hooks = laravel::resolve::<Hooks>().await?;
    if !hooks.has(PostExcerpt::NAME) {
        return Ok(summary);
    }

    let filtered = hooks
        .apply::<PostExcerpt>(
            summary,
            &Excerpting {
                id: post.id,
                meta: Meta::new(),
            },
        )
        .await?;

    Ok(shorten(filtered.split_whitespace().collect::<Vec<_>>().join(" ")))
}

/// Adds the `head` filter's meta tags to a public page; the core's own tags stay as they are...
pub async fn head(template: &str, id: Option<u64>) -> laravel::Result<()> {
    let mut styles = Head::new();
    for url in content::stylesheets().await? {
        styles = styles.link(Link::new("stylesheet", url));
    }
    head::merge(styles);

    let hooks = laravel::resolve::<Hooks>().await?;
    if !hooks.has(HeadMeta::NAME) {
        return Ok(());
    }

    let page = PublicPage {
        template: template.to_owned(),
        id,
        meta: Meta::new(),
    };
    let mut extra = Head::new();
    for tag in hooks.apply::<HeadMeta>(Vec::new(), &page).await? {
        if !CORE_META.contains(&tag.name.as_str()) {
            extra = extra.meta(tag.name, tag.content);
        }
    }
    head::merge(extra);

    Ok(())
}

/// Tags the core writes from the page itself...
const CORE_META: &[&str] = &[
    "description",
    "robots",
    "og:title",
    "og:description",
    "og:url",
    "og:type",
    "og:image",
    "og:site_name",
    "twitter:card",
    "twitter:title",
    "twitter:description",
    "twitter:image",
];
