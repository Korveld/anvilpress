use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn guests_cannot_render_previews(app: Application) {
    app.post("/admin/previews")
        .json(json!({ "content": { "version": 1, "blocks": [] } }))
        .await
        .assert_status(401);
}

#[laravel::test]
async fn previews_render_blocks_like_the_site(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;

    app.post("/admin/previews")
        .acting_as(&author)
        .json(json!({ "content": { "version": 1, "blocks": [
            { "type": "heading", "data": { "level": 2, "text": "Hello" } },
            { "type": "paragraph", "data": { "text": "Some <strong>bold</strong> text.<script>alert(1)</script>" } },
            { "type": "classic", "data": { "markdown": "| a |\n| - |\n| 1 |" } },
        ] } }))
        .await
        .assert_ok()
        .assert_json_path(
            "html",
            "<h2 id=\"h-hello\">Hello</h2>\n<p>Some <strong>bold</strong> text.</p>\n\
             <table><thead><tr><th>a</th></tr></thead><tbody>\n<tr><td>1</td></tr>\n</tbody></table>\n",
        );

    Ok(())
}

#[laravel::test]
async fn previews_refuse_broken_documents(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;

    app.post("/admin/previews")
        .acting_as(&author)
        .json(json!({ "content": "# Markdown is not a document" }))
        .await
        .assert_status(422)
        .assert_invalid(&["content"]);

    Ok(())
}
