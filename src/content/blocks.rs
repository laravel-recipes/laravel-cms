//! The site's content that dynamic blocks show, such as Latest Posts or Page List,
//! loaded once for every page a refresh renders.

use std::collections::{BTreeMap, HashMap};

use laravel::db;
use laravel::time::{Dates, Timestamp};
use regex::Regex;
use serde::Serialize;

use super::{MenuItem, Site};

/// How many recent posts Latest Posts can choose from, and comments Latest Comments.
const RECENT_POSTS: i64 = 100;
const RECENT_COMMENTS: i64 = 20;
/// Latest Posts trims excerpts to at most 100 words.
const EXCERPT_WORDS: usize = 101;

#[derive(Serialize)]
pub struct BlockData {
    name: String,
    tagline: String,
    front_page_id: Option<i64>,
    posts: Vec<PostLink>,
    pages: Vec<PageLink>,
    categories: Vec<TermLink>,
    tags: Vec<TermLink>,
    archives: Vec<MonthLink>,
    comments: Vec<CommentLink>,
    /// Navigation menus made in the block editor, by ID.
    navigations: BTreeMap<i64, Navigation>,
    /// The classic menu, which a navigation block with no menu of its own shows.
    menu: Vec<MenuItem>,
}

#[derive(Serialize)]
struct PostLink {
    id: i64,
    title: String,
    url: String,
    date: Option<String>,
    datetime: Option<String>,
    /// The post's own excerpt, as HTML.
    excerpt: String,
    /// The start of its content as escaped text, for an excerpt when it has none.
    words: String,
    categories: Vec<i64>,
}

#[derive(Serialize)]
struct PageLink {
    id: i64,
    parent: Option<i64>,
    title: String,
    url: String,
}

#[derive(Serialize)]
struct TermLink {
    id: i64,
    name: String,
    url: String,
    parent: Option<i64>,
    count: i64,
}

#[derive(Serialize)]
struct MonthLink {
    label: String,
    url: String,
    count: usize,
}

#[derive(Serialize)]
struct CommentLink {
    id: i64,
    author: String,
    author_url: String,
    entry_title: String,
    url: String,
    date: Option<String>,
    datetime: Option<String>,
    /// The comment's first 20 words, as escaped text.
    excerpt: String,
}

#[derive(Serialize)]
struct Navigation {
    title: String,
    content: String,
}

#[derive(db::FromRow)]
struct EntryRow {
    id: i64,
    parent_id: Option<i64>,
    path: Option<String>,
    title: String,
    excerpt: String,
    content: String,
    published_at: Option<Timestamp>,
}

#[derive(db::FromRow)]
struct TermRow {
    id: i64,
    taxonomy: String,
    name: String,
    slug: String,
    parent_id: Option<i64>,
    count: i64,
}

#[derive(db::FromRow)]
struct EntryTerm {
    entry_id: i64,
    term_id: i64,
}

#[derive(db::FromRow)]
struct CommentRow {
    id: i64,
    author_name: String,
    author_url: String,
    content: String,
    created_at: Option<Timestamp>,
    entry_id: i64,
    entry_title: String,
    entry_path: Option<String>,
}

impl BlockData {
    pub async fn load(site: &Site) -> laravel::Result<Self> {
        let (recent_posts, recent_comments) = (RECENT_POSTS, RECENT_COMMENTS);
        let posts: Vec<EntryRow> = db::query!(
            "SELECT id, parent_id, path, title, excerpt, content, published_at FROM entries
             WHERE type = 'post' AND status = 'publish' AND path IS NOT NULL
             ORDER BY published_at DESC LIMIT {recent_posts}"
        )
        .select_as()
        .await?;
        let pages: Vec<EntryRow> = db::query!(
            "SELECT id, parent_id, path, title, '' AS excerpt, '' AS content, published_at FROM entries
             WHERE type = 'page' AND status = 'publish' AND path IS NOT NULL ORDER BY menu_order, title"
        )
        .select_as()
        .await?;
        // WordPress counts a term's published posts.
        let terms: Vec<TermRow> = db::query!(
            "SELECT t.id, t.taxonomy, t.name, t.slug, t.parent_id, COUNT(e.id) AS count FROM terms t
             LEFT JOIN entry_terms et ON et.term_id = t.id
             LEFT JOIN entries e ON e.id = et.entry_id AND e.type = 'post' AND e.status = 'publish'
             WHERE t.taxonomy IN ('category', 'post_tag')
             GROUP BY t.id, t.taxonomy, t.name, t.slug, t.parent_id ORDER BY t.name"
        )
        .select_as()
        .await?;
        let post_categories: Vec<EntryTerm> = db::query!(
            "SELECT et.entry_id, et.term_id FROM entry_terms et
             JOIN terms t ON t.id = et.term_id WHERE t.taxonomy = 'category'"
        )
        .select_as()
        .await?;
        let months: Vec<EntryRow> = db::query!(
            "SELECT id, parent_id, path, '' AS title, '' AS excerpt, '' AS content, published_at FROM entries
             WHERE type = 'post' AND status = 'publish' AND published_at IS NOT NULL ORDER BY published_at DESC"
        )
        .select_as()
        .await?;
        let comments: Vec<CommentRow> = db::query!(
            "SELECT c.id, c.author_name, c.author_url, c.content, c.created_at, c.entry_id,
                    e.title AS entry_title, e.path AS entry_path
             FROM comments c JOIN entries e ON e.id = c.entry_id AND e.status = 'publish' AND e.path IS NOT NULL
             WHERE c.status = 'approved' AND c.type = 'comment' ORDER BY c.created_at DESC LIMIT {recent_comments}"
        )
        .select_as()
        .await?;
        let navigations: Vec<EntryRow> = db::query!(
            "SELECT id, parent_id, path, title, '' AS excerpt, content, published_at FROM entries
             WHERE type = 'wp_navigation' AND status = 'publish' ORDER BY id"
        )
        .select_as()
        .await?;

        let mut categories_of: HashMap<i64, Vec<i64>> = HashMap::new();
        for row in post_categories {
            categories_of.entry(row.entry_id).or_default().push(row.term_id);
        }
        let url = |row: &EntryRow| site.url(row.id, row.path.as_deref().unwrap_or_default());
        let slash = if site.trailing_slash { "/" } else { "" };

        let mut by_month: Vec<(String, String, usize)> = Vec::new();
        for at in months.iter().filter_map(|row| row.published_at) {
            let key = at.format("/%Y/%m");
            match by_month.last_mut() {
                Some((last, _, count)) if *last == key => *count += 1,
                _ => by_month.push((key, at.format("%B %Y"), 1)),
            }
        }

        let term_links = |taxonomy: &str, base: &str| -> Vec<TermLink> {
            let of_taxonomy: Vec<&TermRow> = terms.iter().filter(|t| t.taxonomy == taxonomy).collect();
            let slugs: HashMap<i64, (&str, Option<i64>)> = of_taxonomy
                .iter()
                .map(|t| (t.id, (t.slug.as_str(), t.parent_id)))
                .collect();
            of_taxonomy
                .iter()
                .map(|term| {
                    // A child category's URL has its parents' slugs too, as WordPress's does.
                    let mut path = vec![term.slug.as_str()];
                    let mut parent = term.parent_id;
                    while let Some((slug, next)) = parent.and_then(|id| slugs.get(&id)).filter(|_| path.len() < 20) {
                        path.push(slug);
                        parent = *next;
                    }
                    path.reverse();
                    TermLink {
                        id: term.id,
                        name: term.name.clone(),
                        url: format!("/{base}/{}{slash}", path.join("/")),
                        parent: term.parent_id.filter(|id| slugs.contains_key(id)),
                        count: term.count,
                    }
                })
                .collect()
        };

        Ok(Self {
            name: site.name.clone(),
            tagline: site.tagline.clone(),
            front_page_id: site.front_page_id,
            posts: posts
                .iter()
                .map(|row| PostLink {
                    id: row.id,
                    title: row.title.clone(),
                    url: url(row),
                    date: row.published_at.map(|at| at.format("%B %-d, %Y")),
                    datetime: row.published_at.map(iso8601),
                    excerpt: row.excerpt.clone(),
                    words: words(&plain_text(&row.content), EXCERPT_WORDS).0,
                    categories: categories_of.remove(&row.id).unwrap_or_default(),
                })
                .collect(),
            pages: pages
                .iter()
                .map(|row| PageLink {
                    id: row.id,
                    parent: row.parent_id,
                    title: row.title.clone(),
                    url: url(row),
                })
                .collect(),
            categories: term_links("category", &site.category_base),
            tags: term_links("post_tag", &site.tag_base),
            archives: by_month
                .into_iter()
                .map(|(path, label, count)| MonthLink {
                    label,
                    url: format!("{path}{slash}"),
                    count,
                })
                .collect(),
            comments: comments
                .into_iter()
                .map(|c| {
                    let (excerpt, trimmed) = words(&plain_text(&c.content), 20);
                    CommentLink {
                        id: c.id,
                        author: c.author_name,
                        author_url: c.author_url,
                        url: site.url(c.entry_id, c.entry_path.as_deref().unwrap_or_default()),
                        entry_title: c.entry_title,
                        date: c.created_at.map(|at| at.format("%B %-d, %Y")),
                        datetime: c.created_at.map(iso8601),
                        excerpt: if trimmed { format!("{excerpt}&hellip;") } else { excerpt },
                    }
                })
                .collect(),
            navigations: navigations
                .into_iter()
                .map(|row| {
                    let navigation = Navigation {
                        title: row.title,
                        content: row.content,
                    };
                    (row.id, navigation)
                })
                .collect(),
            menu: site.menu.clone(),
        })
    }
}

/// A date as WordPress's `c` format writes it. The CMS stores UTC.
pub fn iso8601(at: Timestamp) -> String {
    at.format("%Y-%m-%dT%H:%M:%S+00:00")
}

/// HTML content as escaped text, without block comments, shortcodes or tags.
fn plain_text(html: &str) -> String {
    let comments = Regex::new(r"(?s)<!--.*?-->").unwrap();
    let shortcodes = Regex::new(r"\[/?[a-zA-Z][^\]]*\]").unwrap();
    let text = shortcodes
        .replace_all(&comments.replace_all(html, " "), " ")
        .into_owned();
    ammonia::Builder::empty().clean(&text).to_string()
}

/// The first `limit` words of `text`, and whether there were more.
fn words(text: &str, limit: usize) -> (String, bool) {
    let all: Vec<&str> = text.split_whitespace().collect();
    (
        all.iter().take(limit).copied().collect::<Vec<_>>().join(" "),
        all.len() > limit,
    )
}
