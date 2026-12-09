//! Turns stored entry content (WordPress block markup, shortcodes, or classic
//! HTML) into the HTML a visitor sees.
//!
//! Static blocks already hold their final HTML, so rendering removes their
//! comment delimiters. Shortcodes need a renderer each; ones without one are left
//! out of the page and named in `Rendered::unrendered`.

use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

use regex::{Captures, Regex};

/// A media item that a shortcode may show, such as a gallery image.
pub struct Image {
    pub url: String,
    pub alt: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

pub struct Rendered {
    pub html: String,
    /// Shortcodes and dynamic blocks this page uses that have no renderer yet.
    pub unrendered: BTreeSet<String>,
}

/// What a page's shortcodes may draw on.
pub struct Context<'a> {
    /// Images by media ID: the ones a gallery names, and the ones attached to the entry.
    pub images: &'a HashMap<i64, Image>,
    pub attached: &'a [i64],
}

static DELIMITER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"<!--\s+(/)?wp:([a-z][a-z0-9_-]*/)?([a-z][a-z0-9_-]*)(\s+\{.*?\})?\s+(/)?-->").unwrap()
});
static SHORTCODE_OPEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[(\[?)([A-Za-z][A-Za-z0-9_-]*)((?:\s[^\]]*)?)(/?)\](\]?)").unwrap());
static ATTRIBUTE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"([\w-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s'"]+))"#).unwrap());
static LEADING_IMAGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)^\s*((?:<a [^>]+>\s*)?<img [^>]+>(?:\s*</a>)?)(.*)$").unwrap());
static PARAGRAPH_BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n\s*\n").unwrap());
static BLOCK_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<(?:p|div|h[1-6]|ul|ol|li|blockquote|figure|table|pre|form|section|hr)[\s>/]").unwrap()
});

pub fn render(content: &str, context: &Context) -> Rendered {
    let mut unrendered = BTreeSet::new();
    let html = if content.contains("<!-- wp:") {
        blocks(content, &mut unrendered)
    } else {
        autop(content)
    };
    let html = shortcodes(&html, context, &mut unrendered);
    Rendered { html, unrendered }
}

/// Removes block delimiters. A `core/shortcode` block's text gets paragraphs, as
/// WordPress gives it, and a self-closing block is dynamic: it saved no HTML and
/// needs a renderer.
fn blocks(content: &str, unrendered: &mut BTreeSet<String>) -> String {
    let mut html = String::with_capacity(content.len());
    let mut last = 0;
    let mut shortcode_block_start = None;
    for found in DELIMITER.captures_iter(content) {
        let whole = found.get(0).unwrap();
        let name = format!("{}{}", found.get(2).map_or("core/", |n| n.as_str()), &found[3]);
        let closing = found.get(1).is_some();
        let self_closing = found.get(5).is_some();

        let between = &content[last..whole.start()];
        if shortcode_block_start.is_some() && closing && name == "core/shortcode" {
            html.push_str(&autop(between));
            shortcode_block_start = None;
        } else {
            html.push_str(between);
        }
        if !closing && !self_closing && name == "core/shortcode" {
            shortcode_block_start = Some(whole.end());
        }
        if self_closing {
            unrendered.insert(format!("block {name}"));
        }
        last = whole.end();
    }
    html.push_str(&content[last..]);
    html
}

/// WordPress's `wpautop` for the common cases: blank lines separate paragraphs
/// and single newlines become `<br />`. Text that is already block HTML is kept.
fn autop(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    let mut html = String::new();
    for chunk in PARAGRAPH_BREAK.split(text.trim()) {
        let chunk = chunk.trim();
        if chunk.is_empty() {
            continue;
        }
        // A shortcode on its own isn't a paragraph; WordPress's `shortcode_unautop` agrees.
        let lone_shortcode = chunk.starts_with('[') && chunk.ends_with(']') && !chunk.contains('\n');
        if lone_shortcode || BLOCK_TAG.find(chunk).is_some_and(|m| m.start() == 0) {
            html.push_str(chunk);
        } else {
            html.push_str("<p>");
            html.push_str(&chunk.replace('\n', "<br />\n"));
            html.push_str("</p>");
        }
        html.push('\n');
    }
    html
}

fn shortcodes(html: &str, context: &Context, unrendered: &mut BTreeSet<String>) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(found) = SHORTCODE_OPEN.captures(rest) {
        let whole = found.get(0).unwrap();
        out.push_str(&rest[..whole.start()]);
        let name = found[2].to_owned();

        // `[[name]]` is WordPress's escape for a literal `[name]`.
        if !found[1].is_empty() && !found[5].is_empty() {
            out.push_str(&whole.as_str()[1..whole.len() - 1]);
            rest = &rest[whole.end()..];
            continue;
        }
        if !is_known(&name) && !looks_like_shortcode(&found) {
            out.push_str(whole.as_str());
            rest = &rest[whole.end()..];
            continue;
        }

        let attributes = attributes(&found[3]);
        let after = &rest[whole.end()..];
        let closing = format!("[/{name}]");
        let (inner, consumed) = match after.find(&closing).filter(|_| found[4].is_empty()) {
            Some(end) => (Some(&after[..end]), end + closing.len()),
            None => (None, 0),
        };

        let inner_html = inner.map(|inner| shortcodes(inner, context, unrendered));
        match name.as_str() {
            "caption" | "wp_caption" => out.push_str(&caption(&attributes, inner_html.as_deref().unwrap_or(""))),
            "gallery" => out.push_str(&gallery(&attributes, context)),
            _ => {
                unrendered.insert(format!("shortcode {name}"));
                out.push_str(&format!("<!-- [{name}] has no renderer -->"));
            }
        }
        rest = &after[consumed..];
    }
    out.push_str(rest);
    out
}

fn is_known(name: &str) -> bool {
    crate::wordpress::scan::CORE_SHORTCODES.contains(&name)
}

/// Square brackets in prose, such as `[1]` or `[sic]`, aren't shortcodes. A
/// plugin's shortcode almost always has a hyphen, an underscore or attributes.
fn looks_like_shortcode(found: &Captures) -> bool {
    let name = &found[2];
    name.contains(['-', '_']) || !found[3].trim().is_empty()
}

fn attributes(text: &str) -> HashMap<String, String> {
    ATTRIBUTE
        .captures_iter(text)
        .map(|c| {
            let value = c.get(2).or(c.get(3)).or(c.get(4)).map_or("", |v| v.as_str());
            (c[1].to_lowercase(), value.to_owned())
        })
        .collect()
}

/// WordPress's `img_caption_shortcode`: an image followed by its caption text.
/// Without an image or a width there's nothing to caption, so the text shows as it is.
fn caption(attributes: &HashMap<String, String>, content: &str) -> String {
    let (image, text) = match (attributes.get("caption"), LEADING_IMAGE.captures(content)) {
        (Some(caption), _) => (content.trim().to_owned(), caption.clone()),
        (None, Some(found)) => (found[1].to_owned(), found[2].trim().to_owned()),
        (None, None) => (content.to_owned(), String::new()),
    };
    let width = attributes.get("width").and_then(|w| w.parse::<i64>().ok()).unwrap_or(0);
    if width < 1 || text.is_empty() {
        return content.to_owned();
    }
    let id = attributes
        .get("id")
        .map(|id| format!(r#" id="{}""#, escape(id)))
        .unwrap_or_default();
    let align = attributes.get("align").map_or("alignnone", String::as_str);
    format!(
        r#"<figure{id} style="width: {width}px" class="wp-caption {}">{image}<figcaption class="wp-caption-text">{text}</figcaption></figure>"#,
        escape(align)
    )
}

/// A gallery of the images it names, or of the entry's attached images.
fn gallery(attributes: &HashMap<String, String>, context: &Context) -> String {
    let ids: Vec<i64> = match attributes.get("ids").or(attributes.get("include")) {
        Some(ids) => ids.split(',').filter_map(|id| id.trim().parse().ok()).collect(),
        None => context.attached.to_vec(),
    };
    let images: Vec<&Image> = ids.iter().filter_map(|id| context.images.get(id)).collect();
    if images.is_empty() {
        return String::new();
    }
    let columns = attributes.get("columns").and_then(|c| c.parse().ok()).unwrap_or(3u8);
    let mut html = format!(r#"<figure class="wp-block-gallery has-nested-images columns-{columns}">"#);
    for image in images {
        let size = match (image.width, image.height) {
            (Some(w), Some(h)) => format!(r#" width="{w}" height="{h}""#),
            _ => String::new(),
        };
        html.push_str(&format!(
            r#"<figure class="wp-block-image"><img src="{}" alt="{}"{size} loading="lazy"></figure>"#,
            escape(&image.url),
            escape(&image.alt)
        ));
    }
    html.push_str("</figure>");
    html
}

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render_plain(content: &str) -> Rendered {
        let images = HashMap::new();
        render(
            content,
            &Context {
                images: &images,
                attached: &[],
            },
        )
    }

    #[test]
    fn keeps_saved_block_html_and_drops_delimiters() {
        let rendered = render_plain(
            r#"<!-- wp:heading {"level":3} --><h3 class="wp-block-heading">Hi</h3><!-- /wp:heading --><!-- wp:acme/map {"zoom":4} --><div class="map">Zurich</div><!-- /wp:acme/map -->"#,
        );
        assert_eq!(
            rendered.html,
            r#"<h3 class="wp-block-heading">Hi</h3><div class="map">Zurich</div>"#
        );
        assert!(rendered.unrendered.is_empty());
    }

    #[test]
    fn names_dynamic_blocks_it_cannot_render() {
        let rendered = render_plain("<p>Latest:</p><!-- wp:latest-posts {\"postsToShow\":3} /-->");
        assert_eq!(rendered.html, "<p>Latest:</p>");
        assert_eq!(
            rendered.unrendered,
            BTreeSet::from(["block core/latest-posts".to_owned()])
        );
    }

    #[test]
    fn leaves_out_plugin_shortcodes_but_keeps_escaped_ones_and_prose_brackets() {
        let rendered =
            render_plain(r#"<p>Write [[contact-form-7 id="4"]] [sic].</p>[contact-form-7 id="4" title="Contact"]"#);
        assert_eq!(
            rendered.html,
            "<p>Write [contact-form-7 id=\"4\"] [sic].</p><!-- [contact-form-7] has no renderer -->\n"
        );
        assert_eq!(
            rendered.unrendered,
            BTreeSet::from(["shortcode contact-form-7".to_owned()])
        );
    }

    #[test]
    fn captions_an_image_and_leaves_bare_text_alone() {
        let image = r#"[caption id="attachment_12" align="aligncenter" width="300"]<img src="/van.png" alt="Van"> Our van[/caption]"#;
        assert_eq!(
            render_plain(image).html,
            "<figure id=\"attachment_12\" style=\"width: 300px\" class=\"wp-caption aligncenter\"><img src=\"/van.png\" alt=\"Van\"><figcaption class=\"wp-caption-text\">Our van</figcaption></figure>\n"
        );
        let text = r#"<!-- wp:shortcode -->[caption width="300"]Just text.[/caption]<!-- /wp:shortcode -->"#;
        // WordPress unwraps a paragraph holding only a shortcode, so the text stays bare.
        assert_eq!(render_plain(text).html.trim(), "Just text.");
    }

    #[test]
    fn gives_classic_content_paragraphs() {
        assert_eq!(
            render_plain("One\nline\n\nTwo").html,
            "<p>One<br />\nline</p>\n<p>Two</p>\n"
        );
    }

    #[test]
    fn galleries_show_named_images_in_order_and_skip_missing_ones() {
        let images = HashMap::from([
            (
                12,
                Image {
                    url: "/a.png".into(),
                    alt: "A".into(),
                    width: Some(10),
                    height: Some(5),
                },
            ),
            (
                13,
                Image {
                    url: "/b.png".into(),
                    alt: "B \"q\"".into(),
                    width: None,
                    height: None,
                },
            ),
        ]);
        let html = render(
            r#"[gallery ids="13,99,12"]"#,
            &Context {
                images: &images,
                attached: &[],
            },
        )
        .html;
        let b = html.find("/b.png").unwrap();
        let a = html.find("/a.png").unwrap();
        assert!(b < a, "{html}");
        assert!(html.contains(r#"alt="B &quot;q&quot;""#));
        assert!(
            render(
                r#"[gallery ids=""]"#,
                &Context {
                    images: &images,
                    attached: &[]
                }
            )
            .html
            .trim()
            .is_empty()
        );
    }
}
