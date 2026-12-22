use laravel::prelude::*;
use serde::Serialize;
use serde_json::Value;

use crate::actions;
use crate::support::hooks::{
    self,
    catalog::{Destination, Meta, Rendering},
};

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
    let document = actions::documents::checked(form.content).await?;
    let rendering = Rendering {
        destination: Destination::Preview,
        kind: None,
        id: None,
        meta: Meta::new(),
    };

    Ok(Json(Preview {
        html: hooks::render_content(&document, &rendering).await?,
    }))
}
