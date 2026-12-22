//! The current time, which a plugin has no other way to know.

pub use anvilpress_plugin_api::host::Now;

use crate::{Result, host};

/// Now, in UTC and on the site's clock...
pub fn now() -> Result<Now> {
    host::call(host::now, &())
}
