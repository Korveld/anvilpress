use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn guests_cannot_convert_markdown(app: Application) {
    app.post("/admin/block-conversions")
        .json(json!({ "content": "# Hi" }))
        .await
        .assert_status(401);
}

#[laravel::test]
async fn pasted_markdown_becomes_blocks(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;

    app.post("/admin/block-conversions")
        .acting_as(&author)
        .json(json!({ "content": "## Title\n\nSome **bold** text.\n\n```rust\n    indented();\n```\n\n| a |\n| - |\n| 1 |" }))
        .await
        .assert_ok()
        .assert_json(json!({ "version": 1, "blocks": [
            { "type": "heading", "data": { "level": 2, "text": "Title" } },
            { "type": "paragraph", "data": { "text": "Some <strong>bold</strong> text." } },
            { "type": "code", "data": { "code": "    indented();", "language": "rust" } },
            { "type": "classic", "data": { "markdown": "| a |\n| - |\n| 1 |" } },
        ] }));

    Ok(())
}

#[laravel::test]
async fn there_must_be_something_to_convert(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;

    app.post("/admin/block-conversions")
        .acting_as(&author)
        .json(json!({ "content": "" }))
        .await
        .assert_status(422)
        .assert_invalid(&["content"]);

    Ok(())
}
