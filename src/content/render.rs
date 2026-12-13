//! Prepares stored entry content (WordPress block markup, shortcodes, or classic
//! HTML) for the page renderer, which turns its blocks into HTML.
//!
//! Classic content gets WordPress's paragraphs, and shortcodes are rendered here,
//! because they draw on the site's media. Each shortcode needs a renderer; ones
//! without one are left out of the page and named in `Prepared::unrendered`.

use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

use regex::{Captures, Regex};

use super::images::{self, Source};

/// A media item that a shortcode may show, such as a gallery image.
pub struct Image {
    pub url: String,
    pub alt: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
    /// Its original and resized copies, for `srcset`.
    pub sources: Vec<Source>,
}

pub struct Prepared {
    /// The content, still in block format when it was, with shortcodes rendered.
    pub content: String,
    /// Shortcodes this page uses that have no renderer yet.
    pub unrendered: BTreeSet<String>,
}

/// What a page's shortcodes and images may draw on.
pub struct Context<'a> {
    /// Images by media ID: the ones a gallery names, the ones content shows,
    /// and the ones attached to the entry.
    pub images: &'a HashMap<i64, Image>,
    pub attached: &'a [i64],
    /// Where media files are served from, as `Site::uploads_url`.
    pub uploads_url: &'a str,
    /// The width and height of an image the layout shows above the content,
    /// such as the entry's featured image, which comes first in the page's
    /// loading order.
    pub featured: Option<(i64, i64)>,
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

pub fn prepare(content: &str, context: &Context) -> Prepared {
    let mut unrendered = BTreeSet::new();
    let content = if content.contains("<!-- wp:") {
        shortcode_blocks(content)
    } else {
        autop(content)
    };
    let content = shortcodes(&content, context, &mut unrendered);
    let content = responsive_images(&content, context);
    Prepared { content, unrendered }
}

static IMG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<img\b[^>]*>").unwrap());
static WP_IMAGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\bclass\s*=\s*["'][^"']*\bwp-image-(\d+)\b"#).unwrap());
static IMG_END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)^<img (.+?)[/ ]*>$").unwrap());

/// The media IDs content shows images of, from their `wp-image-12` classes.
pub fn content_image_ids(content: &str) -> Vec<i64> {
    WP_IMAGE
        .captures_iter(content)
        .filter_map(|c| c[1].parse().ok())
        .collect()
}

/// WordPress's `wp_filter_content_tags` for images, in the order of the page:
/// each image of a library item gets its size and `srcset`, then loading hints.
fn responsive_images(html: &str, context: &Context) -> String {
    let mut loading = Loading::default();
    if let Some((width, height)) = context.featured {
        loading.featured(width, height);
    }
    IMG.replace_all(html, |found: &Captures| {
        loading.optimize(&with_srcset(&found[0], context))
    })
    .into_owned()
}

/// The value of a tag's attribute, unescaped no further.
fn attribute(tag: &str, name: &str) -> Option<String> {
    ATTRIBUTE
        .captures_iter(tag)
        .find(|a| a[1].eq_ignore_ascii_case(name))
        .map(|a| a.get(2).or(a.get(3)).or(a.get(4)).map_or("", |v| v.as_str()).to_owned())
}

/// An image of a library item, marked by its `wp-image-12` class, gets its width
/// and height when it has none, and a `srcset` of the item's files of the same
/// shape with `sizes`, so the browser loads the smallest copy that fits. Images
/// that already have a `srcset`, or whose `src` isn't one of the item's files,
/// are left alone.
fn with_srcset(tag: &str, context: &Context) -> String {
    let image = WP_IMAGE
        .captures(tag)
        .and_then(|c| c[1].parse::<i64>().ok())
        .and_then(|id| context.images.get(&id));
    let (Some(image), Some(src), None) = (image, attribute(tag, "src"), attribute(tag, "srcset")) else {
        return tag.to_owned();
    };
    let shown = image
        .sources
        .iter()
        .find(|s| src.ends_with(&format!("/{}", s.file)) || src == s.file);
    let given = attribute(tag, "width")
        .zip(attribute(tag, "height"))
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
    let Some((width, height)) = given.or(shown.map(|s| (s.width, s.height))) else {
        return tag.to_owned();
    };
    let uploads = context.uploads_url.trim_end_matches('/');
    let Some(srcset) = images::srcset(&image.sources, &src, width, height, |file| format!("{uploads}/{file}")) else {
        return tag.to_owned();
    };
    let mut tag = tag.to_owned();
    if given.is_none() {
        tag.insert_str(4, &format!(r#" width="{width}" height="{height}""#));
    }
    let extra = format!(r#" srcset="{}" sizes="{}""#, escape(&srcset), images::sizes(width));
    IMG_END
        .replace(&tag, |end: &Captures| format!("<img {}{extra} />", &end[1]))
        .into_owned()
}

/// The first images of a page that WordPress loads at once instead of lazily:
/// its `wp_omit_loading_attr_threshold`.
const EAGER_IMAGES: usize = 3;

/// The smallest image, in square pixels, that WordPress fetches first.
pub const PRIORITY_PIXELS: i64 = 50_000;

/// WordPress's loading hints for a singular page's images, from
/// `wp_get_loading_optimization_attributes`: every image decodes off the main
/// thread; of those with a width and height, the first three load at once, the
/// first big one of them first of all, and the rest lazily, letting the browser
/// pick their `srcset` copy by their laid-out width. An image that sets its own
/// `loading` or `fetchpriority` keeps it and isn't counted.
#[derive(Default)]
struct Loading {
    /// Images counted so far.
    counted: usize,
    /// Whether an image has been fetched first already.
    prioritized: bool,
}

impl Loading {
    /// Counts an image the layout shows above the content, as WordPress counts
    /// a featured image, which it fetches first when it's big enough.
    fn featured(&mut self, width: i64, height: i64) {
        self.prioritized |= width * height >= PRIORITY_PIXELS;
        self.counted += 1;
    }

    fn optimize(&mut self, tag: &str) -> String {
        let mut tag = tag.to_owned();
        if !tag.contains(" src=\"") {
            return tag;
        }
        if attribute(&tag, "decoding").is_none() {
            tag.insert_str(4, r#" decoding="async""#);
        }
        // As in WordPress, which checks for these exact spellings.
        if !tag.contains(" width=\"") || !tag.contains(" height=\"") {
            return tag;
        }
        let number = |name: &str| attribute(&tag, name).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
        let pixels = number("width") * number("height");
        let fetchpriority = attribute(&tag, "fetchpriority").map(|v| v.to_ascii_lowercase());
        let mut in_viewport = attribute(&tag, "loading").map(|v| v != "lazy");
        match fetchpriority.as_deref() {
            Some("high") if in_viewport != Some(false) => in_viewport = Some(true),
            Some("low") => in_viewport = Some(false),
            _ => {}
        }
        let counts = in_viewport.is_none();
        let in_viewport = in_viewport.unwrap_or(self.counted < EAGER_IMAGES);
        if in_viewport {
            if fetchpriority.as_deref() == Some("high") {
                self.prioritized = true;
            } else if fetchpriority.is_none() && !self.prioritized && pixels >= PRIORITY_PIXELS {
                tag.insert_str(4, r#" fetchpriority="high""#);
                self.prioritized = true;
            }
        } else if fetchpriority.as_deref() != Some("low") && attribute(&tag, "loading").is_none() {
            tag.insert_str(4, r#" loading="lazy""#);
            // A lazy image's `sizes` may start with `auto`, which lets the
            // browser use its laid-out width, as WordPress's `wp_img_tag_add_auto_sizes` does.
            if let Some(sizes) =
                attribute(&tag, "sizes").filter(|s| !s.trim_start().to_ascii_lowercase().starts_with("auto"))
            {
                tag = tag.replacen(&format!(r#"sizes="{sizes}""#), &format!(r#"sizes="auto, {sizes}""#), 1);
            }
        }
        if counts && fetchpriority.as_deref() != Some("auto") {
            self.counted += 1;
        }
        tag
    }
}

/// Gives each `core/shortcode` block's text paragraphs, as WordPress does.
fn shortcode_blocks(content: &str) -> String {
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
        html.push_str(whole.as_str());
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
    let images: Vec<(i64, &Image)> = ids
        .iter()
        .filter_map(|id| Some((*id, context.images.get(id)?)))
        .collect();
    if images.is_empty() {
        return String::new();
    }
    let columns = attributes.get("columns").and_then(|c| c.parse().ok()).unwrap_or(3u8);
    let mut html = format!(r#"<figure class="wp-block-gallery has-nested-images columns-{columns}">"#);
    for (id, image) in images {
        let size = match (image.width, image.height) {
            (Some(w), Some(h)) => format!(r#" width="{w}" height="{h}""#),
            _ => String::new(),
        };
        html.push_str(&format!(
            r#"<figure class="wp-block-image"><img src="{}" alt="{}"{size} class="wp-image-{id}" loading="lazy"></figure>"#,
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

    fn render_plain(content: &str) -> Prepared {
        let images = HashMap::new();
        prepare(
            content,
            &Context {
                images: &images,
                attached: &[],
                uploads_url: "/uploads",
                featured: None,
            },
        )
    }

    #[test]
    fn leaves_blocks_to_the_renderer() {
        let content = r#"<!-- wp:heading {"level":3} --><h3 class="wp-block-heading">Hi</h3><!-- /wp:heading --><!-- wp:latest-posts /-->"#;
        let prepared = render_plain(content);
        assert_eq!(prepared.content, content);
        assert!(prepared.unrendered.is_empty());
    }

    #[test]
    fn leaves_out_plugin_shortcodes_but_keeps_escaped_ones_and_prose_brackets() {
        let rendered =
            render_plain(r#"<p>Write [[contact-form-7 id="4"]] [sic].</p>[contact-form-7 id="4" title="Contact"]"#);
        assert_eq!(
            rendered.content,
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
            render_plain(image).content,
            "<figure id=\"attachment_12\" style=\"width: 300px\" class=\"wp-caption aligncenter\"><img decoding=\"async\" src=\"/van.png\" alt=\"Van\"><figcaption class=\"wp-caption-text\">Our van</figcaption></figure>\n"
        );
        let text = r#"<!-- wp:shortcode -->[caption width="300"]Just text.[/caption]<!-- /wp:shortcode -->"#;
        // WordPress unwraps a paragraph holding only a shortcode, so the text stays bare.
        assert_eq!(
            render_plain(text).content,
            "<!-- wp:shortcode -->Just text.\n<!-- /wp:shortcode -->"
        );
    }

    #[test]
    fn gives_classic_content_paragraphs() {
        assert_eq!(
            render_plain("One\nline\n\nTwo").content,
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
                    sources: vec![],
                },
            ),
            (
                13,
                Image {
                    url: "/b.png".into(),
                    alt: "B \"q\"".into(),
                    width: None,
                    height: None,
                    sources: vec![],
                },
            ),
        ]);
        let html = prepare(
            r#"[gallery ids="13,99,12"]"#,
            &Context {
                images: &images,
                attached: &[],
                uploads_url: "/uploads",
                featured: None,
            },
        )
        .content;
        let b = html.find("/b.png").unwrap();
        let a = html.find("/a.png").unwrap();
        assert!(b < a, "{html}");
        assert!(html.contains(r#"alt="B &quot;q&quot;""#));
        assert!(
            prepare(
                r#"[gallery ids=""]"#,
                &Context {
                    images: &images,
                    attached: &[],
                    uploads_url: "/uploads",
                    featured: None,
                }
            )
            .content
            .trim()
            .is_empty()
        );
    }

    #[test]
    fn content_images_get_wordpress_srcset() {
        let up = "http://localhost:8080/wp-content/uploads";
        let source = |file: &str, width, height| Source {
            file: format!("2026/12/{file}"),
            width,
            height,
        };
        let images = HashMap::from([(
            46,
            Image {
                url: format!("{up}/2026/12/photo.jpg"),
                alt: String::new(),
                width: Some(2000),
                height: Some(1333),
                sources: vec![
                    source("photo-300x200.jpg", 300, 200),
                    source("photo-1024x682.jpg", 1024, 682),
                    source("photo-150x150.jpg", 150, 150),
                    source("photo-768x512.jpg", 768, 512),
                    source("photo-1536x1024.jpg", 1536, 1024),
                    source("photo.jpg", 2000, 1333),
                ],
            },
        )]);
        let context = Context {
            images: &images,
            attached: &[],
            uploads_url: up,
            featured: None,
        };
        // WordPress 7.2 gave this image these attributes as the first on a post's page.
        let html = format!(
            r#"<!-- wp:image {{"id":46}} --><figure class="wp-block-image"><img src="{up}/2026/12/photo-1024x682.jpg" alt="" class="wp-image-46"/></figure><!-- /wp:image -->"#
        );
        assert_eq!(
            prepare(&html, &context).content,
            format!(
                r#"<!-- wp:image {{"id":46}} --><figure class="wp-block-image"><img fetchpriority="high" decoding="async" width="1024" height="682" src="{up}/2026/12/photo-1024x682.jpg" alt="" class="wp-image-46" srcset="{up}/2026/12/photo-1024x682.jpg 1024w, {up}/2026/12/photo-300x200.jpg 300w, {up}/2026/12/photo-768x512.jpg 768w, {up}/2026/12/photo-1536x1024.jpg 1536w, {up}/2026/12/photo.jpg 2000w" sizes="(max-width: 1024px) 100vw, 1024px" /></figure><!-- /wp:image -->"#
            )
        );
        // Another image, an unknown item, and an image with its own srcset stay as they are.
        for kept in [
            format!(r#"<img src="{up}/2026/12/other.jpg" class="wp-image-46">"#),
            format!(r#"<img src="{up}/2026/12/photo.jpg" class="wp-image-47">"#),
            format!(r#"<img src="{up}/2026/12/photo.jpg" class="wp-image-46" srcset="a.jpg 10w">"#),
        ] {
            // Only the loading hint every image gets.
            let html = prepare(&kept, &context).content;
            assert!(
                html.contains(&kept.replacen("<img", r#"<img decoding="async""#, 1)),
                "{html}"
            );
        }
    }

    #[test]
    fn content_images_load_as_wordpress_loads_them() {
        let up = "http://localhost:8080/wp-content/uploads/2026/12";
        let image = |sizes: &[(&str, i64, i64)]| Image {
            url: String::new(),
            alt: String::new(),
            width: None,
            height: None,
            sources: sizes
                .iter()
                .map(|(file, width, height)| Source {
                    file: format!("2026/12/{file}"),
                    width: *width,
                    height: *height,
                })
                .collect(),
        };
        let images = HashMap::from([
            (
                46,
                image(&[
                    ("photo-300x200.jpg", 300, 200),
                    ("photo-1024x682.jpg", 1024, 682),
                    ("photo-768x512.jpg", 768, 512),
                    ("photo.jpg", 2000, 1333),
                ]),
            ),
            (
                47,
                image(&[
                    ("wide-300x150.png", 300, 150),
                    ("wide-768x384.png", 768, 384),
                    ("wide.png", 800, 400),
                ]),
            ),
            (
                48,
                image(&[("tall-75x300.png", 75, 300), ("tall-256x1024.png", 256, 1024)]),
            ),
        ]);
        let block = |id: i64, file: &str| {
            format!(
                r#"<!-- wp:image {{"id":{id}}} --><figure class="wp-block-image"><img src="{up}/{file}" alt="" class="wp-image-{id}"/></figure><!-- /wp:image -->"#
            )
        };
        let content = [
            block(47, "wide-300x150.png"),
            block(46, "photo-1024x682.jpg"),
            r#"<!-- wp:html --><p><img src="https://example.com/x.png" alt="no size"></p><!-- /wp:html -->"#.to_owned(),
            block(48, "tall-75x300.png"),
            format!(r#"<!-- wp:html --><p><img src="{up}/photo-300x200.jpg" width="300" height="200" loading="eager" alt="eager"></p><!-- /wp:html -->"#),
            block(46, "photo-768x512.jpg"),
            block(47, "wide-768x384.png"),
        ]
        .concat();
        let tags = |featured: Option<(i64, i64)>| -> Vec<String> {
            let context = Context {
                images: &images,
                attached: &[],
                uploads_url: "http://localhost:8080/wp-content/uploads",
                featured,
            };
            let html = prepare(&content, &context).content;
            let srcset = Regex::new(r#" srcset="[^"]*""#).unwrap();
            IMG.find_iter(&html)
                .map(|tag| srcset.replace(tag.as_str(), "").replace(&format!("{up}/"), ""))
                .collect()
        };
        // The tags WordPress 7.2 served for this content on a post's page, without
        // and then with an 800x400 featured image above it, `srcset` aside.
        assert_eq!(
            tags(None),
            [
                r#"<img decoding="async" width="300" height="150" src="wide-300x150.png" alt="" class="wp-image-47" sizes="(max-width: 300px) 100vw, 300px" />"#,
                r#"<img fetchpriority="high" decoding="async" width="1024" height="682" src="photo-1024x682.jpg" alt="" class="wp-image-46" sizes="(max-width: 1024px) 100vw, 1024px" />"#,
                r#"<img decoding="async" src="https://example.com/x.png" alt="no size">"#,
                r#"<img decoding="async" width="75" height="300" src="tall-75x300.png" alt="" class="wp-image-48" sizes="(max-width: 75px) 100vw, 75px" />"#,
                r#"<img decoding="async" src="photo-300x200.jpg" width="300" height="200" loading="eager" alt="eager">"#,
                r#"<img loading="lazy" decoding="async" width="768" height="512" src="photo-768x512.jpg" alt="" class="wp-image-46" sizes="auto, (max-width: 768px) 100vw, 768px" />"#,
                r#"<img loading="lazy" decoding="async" width="768" height="384" src="wide-768x384.png" alt="" class="wp-image-47" sizes="auto, (max-width: 768px) 100vw, 768px" />"#,
            ]
        );
        assert_eq!(
            tags(Some((800, 400))),
            [
                r#"<img decoding="async" width="300" height="150" src="wide-300x150.png" alt="" class="wp-image-47" sizes="(max-width: 300px) 100vw, 300px" />"#,
                r#"<img decoding="async" width="1024" height="682" src="photo-1024x682.jpg" alt="" class="wp-image-46" sizes="(max-width: 1024px) 100vw, 1024px" />"#,
                r#"<img decoding="async" src="https://example.com/x.png" alt="no size">"#,
                r#"<img loading="lazy" decoding="async" width="75" height="300" src="tall-75x300.png" alt="" class="wp-image-48" sizes="auto, (max-width: 75px) 100vw, 75px" />"#,
                r#"<img decoding="async" src="photo-300x200.jpg" width="300" height="200" loading="eager" alt="eager">"#,
                r#"<img loading="lazy" decoding="async" width="768" height="512" src="photo-768x512.jpg" alt="" class="wp-image-46" sizes="auto, (max-width: 768px) 100vw, 768px" />"#,
                r#"<img loading="lazy" decoding="async" width="768" height="384" src="wide-768x384.png" alt="" class="wp-image-47" sizes="auto, (max-width: 768px) 100vw, 768px" />"#,
            ]
        );
    }
}
