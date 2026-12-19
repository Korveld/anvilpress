use laravel::prelude::*;

use crate::support::blocks::{self, Document};

/// Markdown pasted into the editor; `content`, as in a post, so the input middleware leave its spaces alone.
#[laravel::input]
#[validate(authenticated)]
pub struct ConversionRequest {
    #[validate(required, max_length(200_000))]
    content: String,
}

/// Turns pasted Markdown into blocks with the same converter that moved the old posts over...
pub async fn store(Valid(form): Valid<ConversionRequest>) -> Json<Document> {
    Json(blocks::from_markdown(&form.content))
}
