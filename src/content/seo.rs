//! Yoast SEO's title and description templates, such as `%%title%% %%sep%% %%sitename%%`,
//! filled in as Yoast's `WPSEO_Replace_Vars` fills them. Entries keep the
//! templates, so a title edited later still gets the site's separator and name.

use std::collections::HashMap;

use regex::Regex;

/// The values a template can name. Variables with no value here are removed,
/// as Yoast removes the ones it can't fill.
pub struct Vars<'a> {
    pub separator: &'a str,
    pub title: &'a str,
    pub sitename: &'a str,
    pub sitedesc: &'a str,
    pub date: Option<&'a str>,
}

pub fn fill(template: &str, vars: &Vars<'_>) -> String {
    let values: HashMap<&str, &str> = [
        ("sep", vars.separator),
        ("title", vars.title),
        ("sitename", vars.sitename),
        ("sitedesc", vars.sitedesc),
        ("date", vars.date.unwrap_or_default()),
    ]
    .into_iter()
    .collect();
    let variable = Regex::new(r"%%([^%]+)%%").unwrap();
    let text = variable.replace_all(template, |found: &regex::Captures| {
        values.get(&found[1]).copied().unwrap_or_default().to_owned()
    });
    // Removed variables can leave separators side by side, which Yoast merges.
    let text = if vars.separator.is_empty() {
        text.into_owned()
    } else {
        let sep = regex::escape(vars.separator);
        Regex::new(&format!(r"{sep}(?:\s*{sep})*"))
            .unwrap()
            .replace_all(&text, vars.separator)
            .into_owned()
    };
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The character a Yoast separator setting, such as `sc-ndash`, shows.
/// Yoast's `sc-lt` and `sc-gt` show `>` and `<`, the other way round.
pub fn separator(setting: &str) -> &'static str {
    match setting {
        "sc-ndash" => "–",
        "sc-mdash" => "—",
        "sc-colon" => ":",
        "sc-middot" => "·",
        "sc-bull" => "•",
        "sc-star" => "*",
        "sc-smstar" => "⋆",
        "sc-pipe" => "|",
        "sc-tilde" => "~",
        "sc-laquo" => "«",
        "sc-raquo" => "»",
        "sc-lt" => ">",
        "sc-gt" => "<",
        _ => "-",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(separator: &str) -> Vars<'_> {
        Vars {
            separator,
            title: "About",
            sitename: "Probe Site",
            sitedesc: "",
            date: None,
        }
    }

    // Expected values are what Yoast 29 rendered for the same templates.
    #[test]
    fn fills_yoast_templates() {
        assert_eq!(
            fill("About Probe %%sep%% Custom SEO Title", &vars("-")),
            "About Probe - Custom SEO Title"
        );
        assert_eq!(
            fill("%%title%% %%page%% %%sep%% %%sitename%%", &vars("–")),
            "About – Probe Site"
        );
        // An empty tagline and an unknown variable leave one separator, not three.
        assert_eq!(
            fill(
                "%%title%% %%sep%% %%sitedesc%% %%sep%% %%focuskw%% %%sep%% %%sitename%%",
                &vars("|")
            ),
            "About | Probe Site"
        );
    }
}
