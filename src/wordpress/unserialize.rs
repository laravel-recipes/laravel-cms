//! PHP's `serialize()` format for plain values, which WordPress uses for arrays
//! in `wp_options`, `wp_usermeta` and `wp_postmeta`. Objects are refused: the
//! importer never needs them, and they're the case that can't round-trip.

#[derive(Debug, Clone, PartialEq)]
pub enum Php {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    /// Keys as strings, in PHP's order.
    Array(Vec<(String, Php)>),
}

impl Php {
    pub fn get(&self, key: &str) -> Option<&Php> {
        match self {
            Php::Array(items) => items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Php::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Php::Int(n) => Some(*n),
            Php::Str(s) => s.parse().ok(),
            _ => None,
        }
    }
}

pub fn unserialize(data: &str) -> Option<Php> {
    let mut parser = Parser {
        data: data.as_bytes(),
        pos: 0,
    };
    let value = parser.value()?;
    (parser.pos == data.len()).then_some(value)
}

struct Parser<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn value(&mut self) -> Option<Php> {
        let kind = *self.data.get(self.pos)?;
        if kind == b'N' {
            self.expect(b"N;")?;
            return Some(Php::Null);
        }
        self.pos += 1;
        self.expect(b":")?;
        match kind {
            b'b' => Some(Php::Bool(self.until(b';')? == "1")),
            b'i' => Some(Php::Int(self.until(b';')?.parse().ok()?)),
            b'd' => Some(Php::Float(self.until(b';')?.parse().ok()?)),
            b's' => {
                // The length counts bytes, not characters.
                let len: usize = self.until(b':')?.parse().ok()?;
                self.expect(b"\"")?;
                let bytes = self.data.get(self.pos..self.pos + len)?;
                self.pos += len;
                self.expect(b"\";")?;
                Some(Php::Str(String::from_utf8_lossy(bytes).into_owned()))
            }
            b'a' => {
                let len: usize = self.until(b':')?.parse().ok()?;
                self.expect(b"{")?;
                let mut items = Vec::with_capacity(len);
                for _ in 0..len {
                    let key = match self.value()? {
                        Php::Str(s) => s,
                        Php::Int(n) => n.to_string(),
                        _ => return None,
                    };
                    items.push((key, self.value()?));
                }
                self.expect(b"}")?;
                Some(Php::Array(items))
            }
            _ => None,
        }
    }

    fn until(&mut self, end: u8) -> Option<String> {
        let rest = self.data.get(self.pos..)?;
        let len = rest.iter().position(|&b| b == end)?;
        let text = std::str::from_utf8(&rest[..len]).ok()?.to_owned();
        self.pos += len + 1;
        Some(text)
    }

    fn expect(&mut self, bytes: &[u8]) -> Option<()> {
        self.data
            .get(self.pos..)?
            .starts_with(bytes)
            .then(|| self.pos += bytes.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_wordpress_capabilities() {
        let caps = unserialize(r#"a:2:{s:6:"editor";b:1;s:13:"administrator";b:0;}"#).unwrap();
        assert_eq!(caps.get("editor"), Some(&Php::Bool(true)));
        assert_eq!(caps.get("administrator"), Some(&Php::Bool(false)));
    }

    #[test]
    fn counts_string_lengths_in_bytes() {
        // "Zürich" is 7 bytes; a parser counting characters would read past the quote.
        let value = unserialize(r#"a:2:{i:0;s:7:"Zürich";i:1;s:2:"ok";}"#).unwrap();
        assert_eq!(value.get("0").and_then(Php::as_str), Some("Zürich"));
        assert_eq!(value.get("1").and_then(Php::as_str), Some("ok"));
    }

    #[test]
    fn reads_nested_attachment_metadata() {
        let meta = unserialize(r#"a:3:{s:5:"width";i:1200;s:6:"height";i:800;s:5:"sizes";a:1:{s:5:"thumb";a:1:{s:4:"file";s:5:"t.jpg";}}}"#).unwrap();
        assert_eq!(meta.get("width").and_then(Php::as_int), Some(1200));
        assert_eq!(
            meta.get("sizes")
                .and_then(|s| s.get("thumb"))
                .and_then(|t| t.get("file"))
                .and_then(Php::as_str),
            Some("t.jpg")
        );
    }

    #[test]
    fn refuses_objects_and_trailing_data() {
        assert_eq!(unserialize(r#"O:8:"stdClass":0:{}"#), None);
        assert_eq!(unserialize("i:1;i:2;"), None);
        assert_eq!(unserialize(r#"s:5:"abc";"#), None);
    }
}
