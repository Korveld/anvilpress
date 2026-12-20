//! Searching the published posts in the site's language. PostgreSQL reduces words to their stems with the text
//! search configuration of a language (`russian` finds «кузнеца» for «кузнец»), so the search and its full-text index
//! use the configuration of the site's language. The framework's search engines always use `english`, which is why
//! the site builds this query itself.

use laravel::db::{self, Builder, Transaction};

use crate::models::Post;

/// The full-text index on `posts.search_text`; its configuration must be the one searches use, or they scan the table...
const INDEX: &str = "posts_search_text_fulltext";

/// PostgreSQL's text search configuration for a site language; languages without one match whole words only...
pub fn text_search_config(language: &str) -> &'static str {
    match language {
        "en" => "english",
        "de" => "german",
        "es" => "spanish",
        "fr" => "french",
        "it" => "italian",
        "nl" => "dutch",
        "pt" => "portuguese",
        "ru" => "russian",
        "tr" => "turkish",
        _ => "simple",
    }
}

/// The published posts with `terms` in the title (any part of a word) or in the text (any form of its words), most
/// relevant first. The two matches are separate queries joined by `union`, so each one uses its own index...
pub fn posts(terms: &str, language: &str) -> Builder<Post> {
    let in_text = db::search(["posts.search_text"], terms).language(text_search_config(language));
    let title_matches = db::table("posts")
        .filter(Post::published() & Post::title.contains(terms))
        .select(["posts.id"]);
    let text_matches = db::table("posts")
        .filter(Post::published())
        .filter(in_text.clone())
        .select(["posts.id"]);

    Post::query()
        .filter(Post::id.is_in(db::union([title_matches, text_matches])))
        .order_by(in_text)
        .order_by(Post::published_at.desc())
        .order_by(Post::id.desc())
}

/// Builds the full-text index for the site's language...
pub async fn create_index(tx: &mut Transaction<'_>, language: &str) -> laravel::Result<()> {
    let config = text_search_config(language);

    tx.schema()
        .alter("posts", |table| {
            table.full_text(["search_text"]).name(INDEX).language(config);
        })
        .await
}

/// Builds the index again for a new site language, so searches in it keep using the index...
pub async fn rebuild_index(language: &str) -> laravel::Result<()> {
    db::transaction(async |tx| {
        tx.schema()
            .alter("posts", |table| {
                table.drop_full_text(INDEX);
            })
            .await?;
        create_index(tx, language).await
    })
    .await
}
