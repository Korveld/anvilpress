use laravel::auth::Authenticated;
use laravel::hash::Password;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use laravel::view::View;
use serde::Serialize;

use crate::actions;
use crate::http::handlers::admin::api_tokens;
use crate::models::{Role, User, UserPolicy};

#[laravel::query]
#[derive(Serialize)]
pub struct UserFilters {
    role: Option<Role>,
    #[validate(max_length(100))]
    search: Option<String>,
}

#[laravel::input]
#[validate(authorize(UserPolicy::create))]
pub struct StoreUser {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    email: String,
    #[validate(required)]
    role: Role,
    #[validate(required, password, confirmed)]
    password: Password,
}

#[laravel::input]
#[validate(authorize(UserPolicy::update, route))]
pub struct UpdateUser {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email, ignore = route))]
    email: String,
    /// Left out when admins edit themselves, since they can't change their own role...
    role: Option<Role>,
    /// A new password the admin sets for the user; empty keeps the current one...
    #[validate(password, confirmed)]
    password: Option<Password>,
}

#[laravel::input]
#[validate(authorize(UserPolicy::delete, route))]
pub struct DestroyUser {
    #[validate(exists(User::id))]
    reassign_to: Option<u64>,
}

/// A user in the list, with how many posts and pages they've written...
#[derive(Serialize)]
struct Row {
    user: User,
    posts: u64,
    pages: u64,
}

/// The role select's options, as `Role` serializes...
const ROLES: [(&str, &str); 3] = [("admin", "Admin"), ("editor", "Editor"), ("author", "Author")];

pub async fn index(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<View> {
    user.authorize(UserPolicy::view_any, ()).await?;

    let filters: UserFilters = request.query().await?;

    let users = User::query()
        .filter(filters.role.map(|role| User::role.eq(role)))
        .filter(
            filters
                .search
                .as_deref()
                .map(|search| User::name.contains(search) | User::email.contains(search)),
        )
        .with_count((User::posts, User::pages))
        .order_by(User::name)
        .order_by(User::id)
        .paginate(20)
        .await?
        .appends(&filters)
        .map(|user| Row {
            posts: user.posts.count(),
            pages: user.pages.count(),
            user,
        });

    let partial = request.header("hx-target") == Some("results");
    let current_id = user.id;

    Ok(view(
        "admin.users.index",
        data! { users, filters, roles => ROLES, current_id },
    )
    .fragment_if(partial, "results"))
}

pub async fn create(Authenticated(user): Authenticated<User>) -> laravel::Result<View> {
    user.authorize(UserPolicy::create, ()).await?;

    Ok(view(
        "admin.users.form",
        data! { target => None::<User>, roles => ROLES, can_change_role => true, can_delete => false, is_self => false },
    ))
}

pub async fn store(Valid(form): Valid<StoreUser>) -> laravel::Result<Redirect> {
    create!(User {
        name: form.name.trim(),
        email: &form.email,
        role: form.role,
        password: &form.password,
    })
    .await?;

    Ok(redirect!(index).with("status", format!("{} can now sign in.", form.email)))
}

pub async fn edit(Authenticated(user): Authenticated<User>, target: User) -> laravel::Result<View> {
    user.authorize(UserPolicy::update, &target).await?;

    let can_change_role = user.can(UserPolicy::change_role, &target).await?;
    let can_delete = user.can(UserPolicy::delete, &target).await?;
    let can_reset_two_factor = user.can(UserPolicy::reset_two_factor, &target).await?;
    let authored = actions::users::authored(&target).await?;
    let heirs: Vec<(String, String)> = User::query()
        .filter(User::id.ne(target.id))
        .order_by(User::name)
        .get()
        .await?
        .into_iter()
        .map(|heir| (heir.id.to_string(), format!("{} ({})", heir.name, heir.email)))
        .collect();
    let is_self = user.id == target.id;
    let api_tokens = api_tokens::of(&target).await?;

    Ok(view(
        "admin.users.form",
        data! {
            target => Some(target),
            roles => ROLES,
            can_change_role,
            can_delete,
            can_reset_two_factor,
            authored,
            heirs,
            is_self,
            api_tokens,
        },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut target: User,
    Valid(form): Valid<UpdateUser>,
) -> laravel::Result<Redirect> {
    let role = match form.role {
        Some(role) if role != target.role => {
            user.authorize(UserPolicy::change_role, &target).await?;
            role
        }
        _ => target.role,
    };

    if form.password.is_some() && user.id == target.id {
        // A new hash would sign the admin out here too; the profile changes it and keeps this session...
        invalid!(password => "Change your own password on your profile page.");
    }

    update!(target {
        name: form.name.trim(),
        email: &form.email,
        role: role,
    })
    .await?;

    // Changing the hash signs the user out everywhere else, so a reset also ends any session someone took over...
    if let Some(password) = &form.password {
        update!(target { password: password }).await?;
    }

    Ok(redirect!(edit, &target).with("status", "User saved."))
}

/// Deletes the user; their posts, pages and files go to the chosen user, since the database won't leave them without an author...
pub async fn destroy(target: User, Valid(form): Valid<DestroyUser>) -> laravel::Result<Redirect> {
    let authored = actions::users::authored(&target).await?;

    let heir = match form.reassign_to {
        Some(id) if id == target.id => invalid!(reassign_to => "Choose someone other than the user you're deleting."),
        Some(id) => Some(User::find_or_fail(id).await?),
        None if !authored.is_empty() => {
            invalid!(reassign_to => "Choose who gets their posts, pages and files.")
        }
        None => None,
    };

    let email = target.email.clone();

    actions::users::delete(target, heir.as_ref()).await?;

    let status = match &heir {
        Some(heir) => format!("{email} deleted. Their content now belongs to {}.", heir.name),
        None => format!("{email} deleted."),
    };

    Ok(redirect!(index).with("status", status))
}
