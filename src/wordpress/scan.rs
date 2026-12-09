//! Finds the blocks and shortcodes a piece of post content uses, for the import
//! report. This only names them; rendering parses the block grammar properly.

use std::sync::LazyLock;

use regex::Regex;

/// Blocks the CMS's version 1 renders natively. Every other block keeps the
/// HTML WordPress saved for it.
pub const CORE_BLOCKS: &[&str] = &[
    "core/paragraph",
    "core/heading",
    "core/list",
    "core/list-item",
    "core/quote",
    "core/image",
    "core/gallery",
    "core/embed",
    "core/buttons",
    "core/button",
    "core/columns",
    "core/column",
    "core/group",
    "core/separator",
    "core/spacer",
    "core/html",
    "core/shortcode",
];

/// Shortcodes WordPress core registers. Plugins register the rest.
pub const CORE_SHORTCODES: &[&str] = &[
    "caption",
    "wp_caption",
    "gallery",
    "audio",
    "video",
    "playlist",
    "embed",
];

static BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<!--\s+wp:([a-z][a-z0-9_-]*/)?([a-z][a-z0-9_-]*)").unwrap());
static SHORTCODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([A-Za-z][A-Za-z0-9_-]*)[\s/\]]").unwrap());

/// Block names, such as `core/paragraph`, once per occurrence.
pub fn blocks(content: &str) -> Vec<String> {
    BLOCK
        .captures_iter(content)
        .map(|c| match c.get(1) {
            Some(namespace) => format!("{}{}", namespace.as_str(), &c[2]),
            None => format!("core/{}", &c[2]),
        })
        .collect()
}

/// Names that look like shortcodes, such as `contact-form-7`. `[[name]]` is
/// WordPress's escape for a literal shortcode, so it's skipped.
pub fn shortcodes(content: &str) -> Vec<String> {
    SHORTCODE
        .captures_iter(content)
        .filter(|c| {
            let start = c.get(0).unwrap().start();
            start == 0 || content.as_bytes()[start - 1] != b'['
        })
        .map(|c| c[1].to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_blocks_but_not_their_closing_comments() {
        let content = r#"<!-- wp:paragraph --><p>Hi</p><!-- /wp:paragraph -->
<!-- wp:acme/pricing-table {"plan":"pro"} /--><!-- wp:image {"id":5} --><figure></figure><!-- /wp:image -->"#;
        assert_eq!(blocks(content), ["core/paragraph", "acme/pricing-table", "core/image"]);
    }

    #[test]
    fn finds_shortcodes_but_not_escaped_ones_or_links() {
        let content = r#"[contact-form-7 id="4"] and [[gallery]] and [caption]x[/caption] and [link](url) [1]"#;
        assert_eq!(shortcodes(content), ["contact-form-7", "caption", "link"]);
    }
}
