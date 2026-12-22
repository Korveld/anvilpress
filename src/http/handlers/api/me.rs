use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde::Serialize;

use crate::http::guards::CurrentToken;
use crate::models::{Role, TokenAccess, User};

#[derive(Debug, Serialize)]
pub struct Me {
    id: u64,
    name: String,
    email: String,
    role: Role,
    token: Token,
}

#[derive(Debug, Serialize)]
struct Token {
    name: String,
    access: TokenAccess,
}

/// Whose token this is, and what it may do...
pub async fn show(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Me>> {
    let Some(token) = request.extension::<CurrentToken>() else {
        laravel::abort!(401);
    };

    Ok(Json(Me {
        id: user.id,
        name: user.name,
        email: user.email,
        role: user.role,
        token: Token {
            name: token.name.clone(),
            access: token.access,
        },
    }))
}
