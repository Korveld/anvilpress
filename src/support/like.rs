//! LIKE patterns built from what people type. For "contains", "starts with" and "ends with" use the framework's
//! `contains`, `starts_with` and `ends_with`, which escape the pattern themselves; this is for what they don't cover.

/// `text` as a LIKE pattern that matches only itself: its `%`, `_` and `\` lose their meaning. With `like`, which
/// ignores case, that's a case-insensitive equality, as the unique indexes on names compare...
pub fn exactly(text: &str) -> String {
    text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

#[cfg(test)]
mod tests {
    use super::exactly;

    #[test]
    fn wildcards_and_the_escape_lose_their_meaning() {
        assert_eq!(exactly("plain"), "plain");
        assert_eq!(exactly(r"100%_a\b"), r"100\%\_a\\b");
    }
}
