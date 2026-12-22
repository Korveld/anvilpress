use laravel::container::Inject;
use laravel::http::File;
use laravel::prelude::*;

use crate::support::plugins::Plugins;

/// What a plugin's own page in the admin may do, wherever it's opened. `sandbox` without `allow-same-origin` gives it an
/// origin of its own: no cookies, no storage and no way into the admin around it, even when someone opens its address
/// in a tab. It loads only files, and reaches the network only through the admin's bridge
/// (`resources/js/plugins/bridge.ts`). Styles may be inline, since charts and the like write them.
const POLICY: &str = "sandbox allow-scripts allow-forms; default-src 'none'; script-src 'self'; \
                      style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; \
                      connect-src 'none'; form-action 'none'; base-uri 'none'; frame-ancestors 'self'";

/// A file from a plugin's `admin/` folder, for the frame of its page, only while the plugin is on and may have one.
/// Nothing here is secret, so anyone may read it: a page without an origin sends no cookies, and its modules and fonts
/// load only with `Access-Control-Allow-Origin`.
pub async fn show(Params((plugin, path)): Params<(String, String)>, plugins: Inject<Plugins>) -> laravel::Result<File> {
    let plugin = plugins
        .get(&plugin)
        .filter(|plugin| plugin.is_enabled() && plugin.manifest.permissions.has_admin_ui())
        .or_abort(404)?;
    let file = plugin.ui_file(&path).filter(|file| file.is_file()).or_abort(404)?;

    // The files name each other without a version, so browsers ask whether they changed...
    Ok(File::new(file)
        .with_header("content-security-policy", POLICY)
        .with_header("access-control-allow-origin", "*")
        .with_header("cache-control", "no-cache"))
}
