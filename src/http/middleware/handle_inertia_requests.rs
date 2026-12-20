use laravel::inertia::{self, Props, props};
use laravel::prelude::*;

use crate::models::SiteSettings;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let site = SiteSettings::current().await?;

        Ok(props! {
            name => site.name,
            timezone => site.timezone,
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
            error => request.session().ok().and_then(|session| session.get::<String>("error")),
        })
    }
}
