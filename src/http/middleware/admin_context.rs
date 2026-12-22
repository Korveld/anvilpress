use laravel::container::Inject;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::models::{
    ActivityPolicy, AppearancePolicy, CategoryPolicy, PagePolicy, PluginPolicy, SettingsPolicy, User, UserPolicy,
};
use crate::support::plugins::{Plugins, pages};

/// Shares what every admin page's layout needs: the signed-in user, and the menu items their role may open, plugins'
/// pages included...
#[middleware]
pub async fn share_admin_context(
    installed: Inject<Plugins>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let user: Option<User> = request.user().await?;

    let (
        can_manage_pages,
        can_manage_terms,
        can_manage_users,
        can_manage_settings,
        can_manage_appearance,
        can_view_activity,
        can_manage_plugins,
    ) = match &user {
        Some(user) => (
            user.can(PagePolicy::view_any, ()).await?,
            user.can(CategoryPolicy::view_any, ()).await?,
            user.can(UserPolicy::view_any, ()).await?,
            user.can(SettingsPolicy::manage, ()).await?,
            user.can(AppearancePolicy::manage, ()).await?,
            user.can(ActivityPolicy::view_any, ()).await?,
            user.can(PluginPolicy::manage, ()).await?,
        ),
        None => (false, false, false, false, false, false, false),
    };

    let plugin_menu = user
        .as_ref()
        .map(|user| pages::menu(&installed, user.role.into()))
        .unwrap_or_default();

    laravel::view::share("plugin_menu", plugin_menu);
    laravel::view::share("current_user", user);
    laravel::view::share("can_manage_pages", can_manage_pages);
    laravel::view::share("can_manage_terms", can_manage_terms);
    laravel::view::share("can_manage_users", can_manage_users);
    laravel::view::share("can_manage_settings", can_manage_settings);
    laravel::view::share("can_manage_appearance", can_manage_appearance);
    laravel::view::share("can_view_activity", can_view_activity);
    laravel::view::share("can_manage_plugins", can_manage_plugins);

    Ok(next.run(request).await)
}
