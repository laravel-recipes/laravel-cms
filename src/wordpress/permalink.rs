//! Posts' URL paths, as WordPress's `get_permalink` builds them from the site's
//! permalink structure, such as `/%year%/%monthnum%/%postname%/`.

use std::collections::HashMap;

use regex::Regex;

use super::snapshot::{Snapshot, Term, WpPost};

/// The tags WordPress replaces in a post's permalink.
const TAGS: &[&str] = &[
    "%year%",
    "%monthnum%",
    "%day%",
    "%hour%",
    "%minute%",
    "%second%",
    "%postname%",
    "%post_id%",
    "%category%",
    "%author%",
    "%pagename%",
];

pub struct Permalinks<'a> {
    structure: &'a str,
    home: &'a str,
    /// Each post's categories, by WordPress's term ID.
    categories_of: HashMap<i64, Vec<&'a Term>>,
    categories: HashMap<i64, &'a Term>,
    default_category: Option<i64>,
    nicenames: HashMap<i64, &'a str>,
}

impl<'a> Permalinks<'a> {
    pub fn new(snapshot: &'a Snapshot) -> Self {
        let option = |name: &str| snapshot.options.get(name).map(String::as_str).unwrap_or("");
        let by_id: HashMap<i64, &Term> = snapshot
            .terms
            .iter()
            .filter(|t| t.taxonomy == "category")
            .map(|t| (t.id, t))
            .collect();
        let mut categories_of: HashMap<i64, Vec<&Term>> = HashMap::new();
        for (post, term, _) in &snapshot.entry_terms {
            if let Some(term) = by_id.get(term) {
                categories_of.entry(*post).or_default().push(term);
            }
        }
        Self {
            structure: option("permalink_structure"),
            home: option("home"),
            categories_of,
            categories: by_id.values().map(|t| (t.term_id, *t)).collect(),
            default_category: option("default_category").parse().ok(),
            nicenames: snapshot.users.iter().map(|u| (u.id, u.nicename.as_str())).collect(),
        }
    }

    /// Whether the site has pretty permalinks. Plain ones answer by ID, such as `?p=123`.
    pub fn has_structure(&self) -> bool {
        !self.structure.is_empty() && !self.structure.contains('?')
    }

    /// A post's URL path without its slashes, such as `2026/12/hello-world`, or
    /// `None` when its permalink uses a tag the importer doesn't know.
    ///
    /// The REST API reports each post's own template, with everything but its
    /// slug filled in by WordPress and its plugins, so that's used when present.
    pub fn post(&self, post: &WpPost) -> Option<String> {
        let template = match &post.permalink_template {
            Some(template) => template.strip_prefix(self.home.trim_end_matches('/'))?.to_owned(),
            None if self.has_structure() => self.fill(self.structure, post),
            None => return None,
        };
        let path = template
            .replace("%postname%", &post.post_name)
            .replace("%pagename%", &post.post_name);
        // Percent-encoded slugs have two characters between their `%`s, and tags more.
        let tag = Regex::new("%[a-z_]{3,}%").unwrap();
        let unknown = path.contains('?') || tag.is_match(&path);
        (!unknown).then(|| path.trim_matches('/').to_owned())
    }

    fn fill(&self, structure: &str, post: &WpPost) -> String {
        // WordPress uses the post's date in the site's time zone.
        let date: Vec<&str> = post.post_date.split(|c: char| !c.is_ascii_digit()).collect();
        let part = |i: usize| date.get(i).copied().unwrap_or_default().to_owned();
        let values = [
            part(0),
            part(1),
            part(2),
            part(3),
            part(4),
            part(5),
            post.post_name.clone(),
            post.id.to_string(),
            self.category(post),
            self.nicenames
                .get(&post.post_author)
                .copied()
                .unwrap_or_default()
                .to_owned(),
            post.post_name.clone(),
        ];
        let mut path = structure.to_owned();
        for (tag, value) in TAGS.iter().zip(values) {
            if path.contains(tag) {
                path = path.replace(tag, &value);
            }
        }
        path
    }

    /// The post's category with the lowest term ID, after its parents, as in
    /// `news/local`; else the default category.
    fn category(&self, post: &WpPost) -> String {
        let first = self
            .categories_of
            .get(&post.id)
            .and_then(|terms| terms.iter().min_by_key(|t| t.term_id).copied());
        let Some(term) = first.or_else(|| self.default_category.and_then(|id| self.categories.get(&id).copied()))
        else {
            return String::new();
        };
        let mut slugs = vec![term.slug.as_str()];
        let mut parent = term.parent;
        while let Some(term) = self.categories.get(&parent).filter(|_| slugs.len() < 20) {
            slugs.push(&term.slug);
            parent = term.parent;
        }
        slugs.reverse();
        slugs.join("/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wordpress::snapshot::User;

    fn term(id: i64, slug: &str, parent: i64) -> Term {
        Term {
            id: id + 100,
            term_id: id,
            taxonomy: "category".to_owned(),
            name: slug.to_owned(),
            slug: slug.to_owned(),
            description: String::new(),
            parent,
        }
    }

    fn post(id: i64, slug: &str, date: &str, author: i64) -> WpPost {
        WpPost {
            id,
            post_type: "post".to_owned(),
            post_status: "publish".to_owned(),
            post_name: slug.to_owned(),
            post_author: author,
            post_date: date.to_owned(),
            // Auckland is 11 hours ahead, so the UTC date is the year before.
            post_date_gmt: "2025-12-31 16:00:00".to_owned(),
            ..WpPost::default()
        }
    }

    // Expected paths are what WordPress 7.2's get_permalink gave for the same posts.
    #[test]
    fn fills_the_permalink_structure_as_wordpress_does() {
        let structure = "/%category%/%author%/%year%/%monthnum%/%day%/%postname%/";
        let snapshot = Snapshot {
            options: HashMap::from([
                ("permalink_structure".to_owned(), structure.to_owned()),
                ("default_category".to_owned(), "1".to_owned()),
            ]),
            users: vec![User {
                id: 6,
                login: "Jane Writer".to_owned(),
                name: "Jane".to_owned(),
                email: "jane@example.com".to_owned(),
                nicename: "jane-w".to_owned(),
                password: None,
                registered: String::new(),
                role: "author".to_owned(),
            }],
            terms: vec![
                term(1, "uncategorized", 0),
                term(2, "news", 0),
                term(3, "guides", 0),
                term(8, "local", 2),
            ],
            // Post 33 is in `local` and `guides`: the lowest term ID wins.
            entry_terms: vec![(32, 108, 0), (33, 108, 0), (33, 103, 1)],
            ..Snapshot::default()
        };
        let permalinks = Permalinks::new(&snapshot);

        let path = |post: &WpPost| permalinks.post(post);
        assert_eq!(
            path(&post(32, "new-year-local", "2026-01-01 05:00:00", 6)).as_deref(),
            Some("news/local/jane-w/2026/01/01/new-year-local")
        );
        assert_eq!(
            path(&post(33, "two-categories", "2026-06-15 12:30:45", 6)).as_deref(),
            Some("guides/jane-w/2026/06/15/two-categories")
        );
        // No category falls back to the default one, and a deleted author leaves an empty segment.
        assert_eq!(
            path(&post(34, "%e6%97%a5%e6%9c%ac", "2026-03-03 09:00:00", 99)).as_deref(),
            Some("uncategorized//2026/03/03/%e6%97%a5%e6%9c%ac")
        );
    }

    #[test]
    fn posts_have_no_path_with_plain_permalinks_or_unknown_tags() {
        for structure in ["", "/%postformat%/%postname%/"] {
            let snapshot = Snapshot {
                options: HashMap::from([("permalink_structure".to_owned(), structure.to_owned())]),
                ..Snapshot::default()
            };
            assert_eq!(
                Permalinks::new(&snapshot).post(&post(1, "hello", "2026-12-10 11:34:42", 1)),
                None
            );
        }
    }

    #[test]
    fn the_rest_api_template_wins_over_the_structure() {
        let snapshot = Snapshot {
            options: HashMap::from([
                ("permalink_structure".to_owned(), "/%postname%/".to_owned()),
                ("home".to_owned(), "https://wp.test".to_owned()),
            ]),
            ..Snapshot::default()
        };
        let mut post = post(1, "hello", "2026-12-10 11:34:42", 1);
        post.permalink_template = Some("https://wp.test/2026/12/%postname%/".to_owned());
        assert_eq!(Permalinks::new(&snapshot).post(&post).as_deref(), Some("2026/12/hello"));
    }
}
