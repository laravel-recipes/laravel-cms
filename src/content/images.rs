//! Responsive images as WordPress makes them: the resized copies it saves of
//! each uploaded image, and the `srcset` it builds from them. The arithmetic
//! follows `wp_constrain_dimensions`, `image_resize_dimensions` and
//! `wp_calculate_image_srcset`, so copies get WordPress's sizes and names, and
//! imported and uploaded images get the same `srcset`.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::webp::WebPEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use serde_json::{Map, Value, json};

/// The widest copy WordPress puts in a `srcset`, its `max_srcset_image_width`.
const MAX_SRCSET_WIDTH: i64 = 2048;

/// WordPress's JPEG quality for resized copies.
const JPEG_QUALITY: u8 = 82;

/// An image size a site makes copies in, such as `medium`, 300 by 300 at most.
/// A limit of 0 leaves that side free.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageSize {
    pub name: String,
    pub width: i64,
    pub height: i64,
    pub crop: bool,
}

impl ImageSize {
    /// The sizes a site makes, in the order WordPress makes them and lists them
    /// in an image's metadata, from its Media settings or WordPress's defaults.
    pub fn for_site(setting: &dyn Fn(&str) -> Option<String>) -> Vec<Self> {
        let number = |key: &str, default: i64| setting(key).and_then(|v| v.trim().parse().ok()).unwrap_or(default);
        let size = |name: &str, width: i64, height: i64, crop: bool| Self {
            name: name.to_owned(),
            width,
            height,
            crop,
        };
        vec![
            size(
                "medium",
                number("medium_size_w", 300),
                number("medium_size_h", 300),
                false,
            ),
            size(
                "large",
                number("large_size_w", 1024),
                number("large_size_h", 1024),
                false,
            ),
            size(
                "thumbnail",
                number("thumbnail_size_w", 150),
                number("thumbnail_size_h", 150),
                setting("thumbnail_crop").is_none_or(|crop| !matches!(crop.trim(), "" | "0")),
            ),
            size(
                "medium_large",
                number("medium_large_size_w", 768),
                number("medium_large_size_h", 0),
                false,
            ),
            size("1536x1536", 1536, 1536, false),
            size("2048x2048", 2048, 2048, false),
        ]
    }
}

/// WordPress's `wp_constrain_dimensions`: the largest size within the limits
/// that keeps the image's shape. A limit of 0 leaves that side free.
pub fn constrain(width: i64, height: i64, max_width: i64, max_height: i64) -> (i64, i64) {
    if max_width <= 0 && max_height <= 0 {
        return (width, height);
    }
    let did_width = max_width > 0 && width > 0 && width > max_width;
    let did_height = max_height > 0 && height > 0 && height > max_height;
    let width_ratio = if did_width {
        max_width as f64 / width as f64
    } else {
        1.0
    };
    let height_ratio = if did_height {
        max_height as f64 / height as f64
    } else {
        1.0
    };
    let (smaller, larger) = (width_ratio.min(height_ratio), width_ratio.max(height_ratio));
    let ratio =
        if (width as f64 * larger).round() as i64 > max_width || (height as f64 * larger).round() as i64 > max_height {
            smaller
        } else {
            larger
        };
    let mut w = ((width as f64 * ratio).round() as i64).max(1);
    let mut h = ((height as f64 * ratio).round() as i64).max(1);
    if did_width && w == max_width - 1 {
        w = max_width;
    }
    if did_height && h == max_height - 1 {
        h = max_height;
    }
    (w, h)
}

/// A copy's size and the part of the original it shows.
#[derive(Debug, PartialEq)]
pub struct Resize {
    pub width: i64,
    pub height: i64,
    /// The area cut from the original: x, y, width and height.
    pub crop: (i64, i64, i64, i64),
}

/// WordPress's `image_resize_dimensions`: what copy an image gets in a size, or
/// none when the copy would be the original's size, because WordPress never
/// enlarges an image.
pub fn resize(width: i64, height: i64, size: &ImageSize) -> Option<Resize> {
    if width <= 0 || height <= 0 || (size.width <= 0 && size.height <= 0) {
        return None;
    }
    let resized = if size.crop {
        let aspect = width as f64 / height as f64;
        let mut new_w = size.width.min(width);
        let mut new_h = size.height.min(height);
        if new_w <= 0 {
            new_w = (new_h as f64 * aspect).round() as i64;
        }
        if new_h <= 0 {
            new_h = (new_w as f64 / aspect).round() as i64;
        }
        let ratio = (new_w as f64 / width as f64).max(new_h as f64 / height as f64);
        let crop_w = (new_w as f64 / ratio).round() as i64;
        let crop_h = (new_h as f64 / ratio).round() as i64;
        Resize {
            width: new_w,
            height: new_h,
            crop: ((width - crop_w) / 2, (height - crop_h) / 2, crop_w, crop_h),
        }
    } else {
        let (new_w, new_h) = constrain(width, height, size.width, size.height);
        Resize {
            width: new_w,
            height: new_h,
            crop: (0, 0, width, height),
        }
    };
    let same = |a: i64, b: i64| (a - b).abs() <= 1;
    (!(same(resized.width, width) && same(resized.height, height))).then_some(resized)
}

/// A resized copy to store beside the original, named by adding its suffix,
/// such as `-300x200`, to the original's name: `boiler-300x200.jpg`.
pub struct Copy {
    pub suffix: String,
    pub bytes: Vec<u8>,
}

/// An uploaded image's shape and the copies to store beside it.
pub struct Made {
    /// Its width and height as people see it, after any camera rotation.
    pub width: i64,
    pub height: i64,
    pub mime_type: &'static str,
    /// Each size's name and copy, by its suffix.
    pub sizes: Vec<(String, Resize, String)>,
    pub copies: Vec<Copy>,
}

impl Made {
    /// The `sizes` column for an original stored as `stem.extension`.
    pub fn sizes_for(&self, stem: &str, extension: &str) -> Value {
        let sizes: Map<String, Value> = self
            .sizes
            .iter()
            .map(|(name, resized, suffix)| {
                let file = format!("{stem}{suffix}.{extension}");
                let size = json!({ "file": file, "width": resized.width, "height": resized.height, "mime_type": self.mime_type });
                (name.clone(), size)
            })
            .collect();
        Value::Object(sizes)
    }
}

/// Makes an uploaded image's copies in each of the site's sizes, as WordPress
/// does on upload, turned the way the camera recorded. Returns `None` for files
/// the resizer can't read, such as an AVIF, which then get no copies.
pub fn make(bytes: &[u8], sizes: &[ImageSize]) -> Option<Made> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let format = reader.format()?;
    let mime = format.to_mime_type();
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    let (width, height) = (image.width() as i64, image.height() as i64);

    let mut made = Made {
        width,
        height,
        mime_type: mime,
        sizes: Vec::new(),
        copies: Vec::new(),
    };
    for size in sizes {
        let Some(resized) = resize(width, height, size) else {
            continue;
        };
        // Two sizes of the same dimensions share one copy, as in WordPress.
        let suffix = format!("-{}x{}", resized.width, resized.height);
        if !made.copies.iter().any(|copy| copy.suffix == suffix) {
            let (x, y, w, h) = resized.crop;
            let copy = image.crop_imm(x as u32, y as u32, w as u32, h as u32).resize_exact(
                resized.width as u32,
                resized.height as u32,
                FilterType::CatmullRom,
            );
            made.copies.push(Copy {
                suffix: suffix.clone(),
                bytes: encode(&copy, format)?,
            });
        }
        made.sizes.push((size.name.clone(), resized, suffix));
    }
    Some(made)
}

fn encode(image: &DynamicImage, format: ImageFormat) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    match format {
        ImageFormat::Jpeg => image
            .to_rgb8()
            .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, JPEG_QUALITY))
            .ok()?,
        // The encoder writes lossless WebP only.
        ImageFormat::WebP => image
            .to_rgba8()
            .write_with_encoder(WebPEncoder::new_lossless(&mut bytes))
            .ok()?,
        format => image.write_to(&mut Cursor::new(&mut bytes), format).ok()?,
    }
    Some(bytes)
}

/// One file of an image: its original or a resized copy, by its path on the
/// media disk, such as `2026/12/boiler-300x200.jpg`.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub file: String,
    pub width: i64,
    pub height: i64,
}

/// The order WordPress makes sizes in, which its metadata keeps. Databases
/// don't keep JSON keys in order, so `sources` sorts by this, with sizes a theme
/// added after these, by name.
const SIZE_ORDER: &[&str] = &["medium", "large", "thumbnail", "medium_large", "1536x1536", "2048x2048"];

/// An image's files in the order WordPress's `srcset` takes them: its copies in
/// the order WordPress made them, then the original. A GIF's original is left
/// out, as WordPress leaves it out, since it may be animated.
pub fn sources(file: &str, width: Option<i64>, height: Option<i64>, sizes: Option<&Value>) -> Vec<Source> {
    let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder);
    let sizes = sizes.and_then(Value::as_object);
    let mut named: Vec<(&String, &Value)> = sizes.into_iter().flatten().collect();
    named.sort_by_key(|(name, _)| {
        let known = SIZE_ORDER.iter().position(|known| known == name);
        (known.unwrap_or(SIZE_ORDER.len()), name.to_string())
    });
    let mut sources: Vec<Source> = named
        .into_iter()
        .filter_map(|(_, size)| {
            let name = size["file"]
                .as_str()
                .filter(|name| !name.is_empty() && !name.contains('/'))?;
            Some(Source {
                file: if folder.is_empty() {
                    name.to_owned()
                } else {
                    format!("{folder}/{name}")
                },
                width: size["width"].as_i64()?,
                height: size["height"].as_i64()?,
            })
        })
        .collect();
    let gif = sizes
        .and_then(|s| s.get("thumbnail"))
        .and_then(|t| t["mime_type"].as_str())
        == Some("image/gif");
    if let (Some(width), Some(height), false) = (width, height, gif) {
        sources.push(Source {
            file: file.to_owned(),
            width,
            height,
        });
    }
    sources
}

/// WordPress's `wp_image_matches_ratio`: whether two sizes have the same shape,
/// to within a pixel.
fn same_shape(width: i64, height: i64, other_width: i64, other_height: i64) -> bool {
    let (constrained, expected) = if width > other_width {
        (constrain(width, height, other_width, 0), (other_width, other_height))
    } else {
        (constrain(other_width, other_height, width, 0), (width, height))
    };
    (constrained.0 - expected.0).abs() <= 1 && (constrained.1 - expected.1).abs() <= 1
}

/// WordPress's `srcset` for an image shown at `width` by `height` from the file
/// at `src`: every file of the same shape up to 2048 pixels wide, the shown one
/// first, with URLs from `url`. None when `src` isn't one of the image's files or
/// there's nothing to choose from.
pub fn srcset(sources: &[Source], src: &str, width: i64, height: i64, url: impl Fn(&str) -> String) -> Option<String> {
    let src = src.split(['?', '#']).next().unwrap_or_default();
    let mut chosen: Vec<(i64, String)> = Vec::new();
    let mut src_matched = false;
    for source in sources {
        let is_src = !src_matched && (src == source.file || src.ends_with(&format!("/{}", source.file)));
        src_matched |= is_src;
        if (source.width > MAX_SRCSET_WIDTH && !is_src) || !same_shape(width, height, source.width, source.height) {
            continue;
        }
        let candidate = (source.width, format!("{} {}w", url(&source.file), source.width));
        if is_src {
            chosen.retain(|(w, _)| *w != source.width);
            chosen.insert(0, candidate);
        } else if let Some(existing) = chosen.iter_mut().find(|(w, _)| *w == source.width) {
            *existing = candidate;
        } else {
            chosen.push(candidate);
        }
    }
    (src_matched && chosen.len() > 1).then(|| chosen.into_iter().map(|(_, c)| c).collect::<Vec<_>>().join(", "))
}

/// WordPress's default `sizes` for an image shown `width` pixels wide.
pub fn sizes(width: i64) -> String {
    format!("(max-width: {width}px) 100vw, {width}px")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> Vec<ImageSize> {
        ImageSize::for_site(&|_| None)
    }

    #[test]
    fn copies_get_wordpress_sizes() {
        // WordPress 7.2 made these for a 2000x1333 photo, a 800x400 image, and a
        // tall 600x2400 one, under the default Media settings.
        let made = |w: i64, h: i64| -> Vec<(String, i64, i64)> {
            defaults()
                .iter()
                .filter_map(|size| resize(w, h, size).map(|r| (size.name.clone(), r.width, r.height)))
                .collect()
        };
        let named = |list: &[(&str, i64, i64)]| -> Vec<(String, i64, i64)> {
            list.iter().map(|(n, w, h)| (n.to_string(), *w, *h)).collect()
        };
        assert_eq!(
            made(2000, 1333),
            named(&[
                ("medium", 300, 200),
                ("large", 1024, 682),
                ("thumbnail", 150, 150),
                ("medium_large", 768, 512),
                ("1536x1536", 1536, 1024),
            ])
        );
        assert_eq!(
            made(800, 400),
            named(&[
                ("medium", 300, 150),
                ("thumbnail", 150, 150),
                ("medium_large", 768, 384)
            ])
        );
        assert_eq!(
            made(600, 2400),
            named(&[
                ("medium", 75, 300),
                ("large", 256, 1024),
                ("thumbnail", 150, 150),
                ("1536x1536", 384, 1536),
                ("2048x2048", 512, 2048),
            ])
        );
        // A thumbnail crops the middle of the image.
        let thumbnail = &defaults()[2];
        assert_eq!(resize(800, 400, thumbnail).unwrap().crop, (200, 0, 400, 400));
        // Nothing is enlarged.
        assert!(defaults().iter().all(|size| resize(120, 90, size).is_none()));
    }

    #[test]
    fn srcset_matches_wordpress() {
        // A 2000x1333 photo's metadata from WordPress 7.2, keys sorted as a
        // database returns them, and the `srcset` WordPress gave it.
        let sizes = json!({
            "1536x1536": { "file": "photo-1536x1024.jpg", "width": 1536, "height": 1024 },
            "large": { "file": "photo-1024x682.jpg", "width": 1024, "height": 682 },
            "medium": { "file": "photo-300x200.jpg", "width": 300, "height": 200 },
            "medium_large": { "file": "photo-768x512.jpg", "width": 768, "height": 512 },
            "thumbnail": { "file": "photo-150x150.jpg", "width": 150, "height": 150 },
        });
        let sources = sources("2026/12/photo.jpg", Some(2000), Some(1333), Some(&sizes));
        let url = |file: &str| format!("http://localhost:8080/wp-content/uploads/{file}");
        let up = "http://localhost:8080/wp-content/uploads/2026/12";
        assert_eq!(
            srcset(&sources, &format!("{up}/photo-1024x682.jpg"), 1024, 682, url).as_deref(),
            Some(
                format!(
                    "{up}/photo-1024x682.jpg 1024w, {up}/photo-300x200.jpg 300w, {up}/photo-768x512.jpg 768w, \
                     {up}/photo-1536x1024.jpg 1536w, {up}/photo.jpg 2000w"
                )
                .as_str()
            )
        );
        assert_eq!(
            srcset(&sources, &format!("{up}/photo.jpg"), 2000, 1333, url).as_deref(),
            Some(
                format!(
                    "{up}/photo.jpg 2000w, {up}/photo-300x200.jpg 300w, {up}/photo-1024x682.jpg 1024w, \
                     {up}/photo-768x512.jpg 768w, {up}/photo-1536x1024.jpg 1536w"
                )
                .as_str()
            )
        );
        // The square thumbnail has nothing of its shape to choose from, and
        // another image's file, even one whose name ends the same way, gets none.
        assert_eq!(
            srcset(&sources, &format!("{up}/photo-150x150.jpg"), 150, 150, url),
            None
        );
        assert_eq!(srcset(&sources, &format!("{up}/old-photo.jpg"), 2000, 1333, url), None);
    }
}
