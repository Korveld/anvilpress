use laravel::auth::{Authenticatable, RememberToken, policy};
use laravel::crypt::Encrypted;
use laravel::hash::PasswordHash;
use laravel::model::{Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Media, Page, Post};

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub email: String,
    #[default]
    pub role: Role,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    /// The authenticator app's secret, in base32; set when setup starts, in use once `two_factor_confirmed_at` is...
    #[serde(skip)]
    pub two_factor_secret: Option<Encrypted<String>>,
    /// Codes that each sign in once without the app, for a lost phone...
    #[serde(skip)]
    pub two_factor_recovery_codes: Option<Encrypted<Vec<String>>>,
    pub two_factor_confirmed_at: Option<Timestamp>,
    /// The time step of the last accepted code; a code is never accepted twice...
    #[serde(skip)]
    pub two_factor_last_step: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many(foreign_key = "author_id")]
    pub posts: HasMany<Post>,
    #[has_many(foreign_key = "author_id")]
    pub pages: HasMany<Page>,
    #[has_many(foreign_key = "author_id")]
    pub media: HasMany<Media>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Admin,
    Editor,
    Author,
}

impl From<Role> for anvilpress_plugin_api::admin::Role {
    fn from(role: Role) -> Self {
        match role {
            Role::Admin => Self::Admin,
            Role::Editor => Self::Editor,
            Role::Author => Self::Author,
        }
    }
}

impl User {
    /// Signing in takes a code from an authenticator app as well as the password...
    pub fn has_two_factor(&self) -> bool {
        self.two_factor_confirmed_at.is_some() && self.two_factor_secret.is_some()
    }

    pub fn is_admin(&self) -> bool {
        self.role == Role::Admin
    }

    /// Admins and editors manage everyone's content; authors only their own...
    pub fn manages_content(&self) -> bool {
        matches!(self.role, Role::Admin | Role::Editor)
    }
}

pub struct UserPolicy;

#[policy]
impl UserPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin()
    }

    pub fn create(user: &User) -> bool {
        user.is_admin()
    }

    pub fn update(user: &User, _target: &User) -> bool {
        user.is_admin()
    }

    /// Admins can't demote or delete themselves, so a site always keeps an admin...
    pub fn change_role(user: &User, target: &User) -> bool {
        user.is_admin() && user.id != target.id
    }

    pub fn reset_two_factor(user: &User, target: &User) -> bool {
        user.is_admin() && user.id != target.id
    }

    pub fn delete(user: &User, target: &User) -> bool {
        user.is_admin() && user.id != target.id
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }

    pub fn admin(self) -> Self {
        self.state(|user, _| user.role(Role::Admin))
    }

    pub fn editor(self) -> Self {
        self.state(|user, _| user.role(Role::Editor))
    }
}
