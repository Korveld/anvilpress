use laravel::auth::policy;
use laravel::model::{BelongsTo, create, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::models::User;

/// Every token starts with this, so secret scanners and people know one when they see it...
const PREFIX: &str = "anvil_";
const SECRET_LENGTH: usize = 40;
const SHOWN: usize = PREFIX.len() + 6;

/// A token for the JSON API (`/api/v1`). It acts as its user, under the same policies, and only reads unless its
/// `access` says otherwise...
#[model]
pub struct ApiToken {
    pub id: u64,
    pub user_id: u64,
    pub name: String,
    /// The token's SHA-256 hash; a token is random, so it needs no slower hash...
    #[serde(skip)]
    pub hash: String,
    /// The token's first characters, to tell tokens apart...
    pub prefix: String,
    pub access: TokenAccess,
    pub last_used_at: Option<Timestamp>,
    pub expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TokenAccess {
    Read,
    Write,
}

impl ApiToken {
    /// Makes a token for `user`; the text returned with it is the only copy there will ever be...
    pub async fn issue(
        user: &User,
        name: &str,
        access: TokenAccess,
        expires_at: Option<Timestamp>,
    ) -> laravel::Result<(Self, String)> {
        let token = format!("{PREFIX}{}", laravel::str::random(SECRET_LENGTH));
        let row = create!(ApiToken {
            user_id: user.id,
            name: name,
            hash: Self::hash_of(&token),
            prefix: &token[..SHOWN],
            access: access,
            expires_at: expires_at,
        })
        .await?;

        Ok((row, token))
    }

    /// The row of a token as a client sent it, expired or not...
    pub async fn find_by_token(token: &str) -> laravel::Result<Option<Self>> {
        ApiToken::query()
            .filter(ApiToken::hash.eq(Self::hash_of(token)))
            .first()
            .await
    }

    pub fn is_expired(&self) -> bool {
        self.expires_at.is_some_and(|at| at <= laravel::now().timestamp())
    }

    fn hash_of(token: &str) -> String {
        hex::encode(Sha256::digest(token))
    }
}

pub struct ApiTokenPolicy;

/// Everyone makes and revokes their own; admins revoke anyone's...
#[policy]
impl ApiTokenPolicy {
    pub fn delete(user: &User, token: &ApiToken) -> bool {
        user.is_admin() || user.id == token.user_id
    }
}
