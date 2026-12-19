use laravel::prelude::*;
use serde::Serialize;
use serde_json::Value;

use crate::http::handlers::admin::editor;
use crate::support::blocks;

#[laravel::input]
#[validate(authenticated)]
pub struct PreviewRequest {
    content: Option<Value>,
}

#[derive(Serialize)]
pub struct Preview {
    html: String,
}

/// Renders the editor's blocks exactly as the public site will...
pub async fn store(Valid(form): Valid<PreviewRequest>) -> laravel::Result<Json<Preview>> {
    let document = editor::content(form.content)?;

    Ok(Json(Preview {
        html: blocks::render(&document),
    }))
}
