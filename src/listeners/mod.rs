pub mod activity;
pub mod hooks;
pub mod lockout;
pub mod page_cache;

use laravel::event::{Event, listener};

use crate::events::ExampleEvent;

#[listener]
pub async fn handle_example(event: Event<ExampleEvent>) {
    tracing::info!(id = event.id, "Example event received");
}
