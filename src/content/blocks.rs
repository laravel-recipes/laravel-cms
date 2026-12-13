//! The site's content that dynamic blocks show, such as Latest Posts or Page List,
//! loaded once for every page a refresh renders.

use std::collections::{BTreeMap, HashMap};

use laravel::db::{self, col};
use laravel::time::Timestamp;
use regex::Regex;
use serde::Serialize;

use super::{Media, MenuItem, Site, term_path};

/// How many recent comments Latest Comments can choose from.
const RECENT_COMMENTS: i64 = 20;
/// Excerpts are trimmed to at most 100 words, and one more says the content goes on.
const EXCERPT_WORDS: usize = 101;

#[derive(Serialize)]
pub struct BlockData {
    name: String,
    tagline: String,
    front_page_id: Option<i64>,
    /// Every published post, newest first, for Latest Posts, Query Loops and archives.
    posts: Vec<Listed>,
    /// Published pages, by menu order then title.
    pages: Vec<Listed>,
    /// Authors' display names, by user ID.
    authors: BTreeMap<i64, String>,
    posts_per_page: usize,
    comment_depth: usize,
    comments_newest_first: bool,
    categories: Vec<TermLink>,
    tags: Vec<TermLink>,
    archives: Vec<MonthLink>,
    comments: Vec<CommentLink>,
    /// Navigation menus made in the block editor, by ID.
    navigations: BTreeMap<i64, Navigation>,
    /// The classic menu, which a navigation block with no menu of its own shows.
    menu: Vec<MenuItem>,
}

/// A published post or page as lists show it.
#[derive(Serialize)]
pub struct Listed {
    id: i64,
    #[serde(rename = "type")]
    kind: String,
    parent: Option<i64>,
    menu_order: i64,
    title: String,
    url: String,
    date: Option<String>,
    datetime: Option<String>,
    timestamp: Option<i64>,
    /// Its own excerpt, as WordPress stores it.
    excerpt: String,
    /// The start of its content as escaped text, for an excerpt when it has none.
    words: String,
    author: Option<i64>,
    categories: Vec<i64>,
    tags: Vec<i64>,
    featured: Option<Featured>,
    /// Its approved comments.
    comment_count: i64,
}

#[derive(Serialize)]
struct Featured {
    url: String,
    alt: String,
    width: Option<i64>,
    height: Option<i64>,
}

#[derive(Serialize)]
struct TermLink {
    id: i64,
    name: String,
    slug: String,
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
    title: String,
    content: String,
    published_at: Option<Timestamp>,
}

#[derive(db::FromRow)]
struct ListedRow {
    id: i64,
    #[db(rename = "type")]
    kind: String,
    parent_id: Option<i64>,
    menu_order: i64,
    path: Option<String>,
    title: String,
    excerpt: String,
    content: String,
    author_id: Option<i64>,
    featured_media_id: Option<i64>,
    published_at: Option<Timestamp>,
}

#[derive(db::FromRow)]
struct CommentCount {
    entry_id: i64,
    count: i64,
}

#[derive(db::FromRow)]
struct Author {
    id: i64,
    name: String,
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
    /// The site's content, with every published post and page, or only those in
    /// `only`, such as the results of a search, which renders on each request.
    pub async fn load(site: &Site, only: Option<&[i64]>) -> laravel::Result<Self> {
        let recent_comments = RECENT_COMMENTS;
        let listed: Vec<ListedRow> = match only {
            Some([]) => Vec::new(),
            _ => {
                db::table("entries")
                    .select([
                        "id",
                        "type",
                        "parent_id",
                        "menu_order",
                        "path",
                        "title",
                        "excerpt",
                        "content",
                        "author_id",
                        "featured_media_id",
                        "published_at",
                    ])
                    .filter(col("type").is_in(["post", "page"]))
                    .filter(col("status").eq("publish"))
                    .filter(!col("path").is_null())
                    .when_some(only, |query, ids| query.filter(col("id").is_in(ids.to_vec())))
                    .order_by(col("published_at").desc())
                    .order_by(col("id").desc())
                    .get()
                    .await?
            }
        };
        let featured: Vec<Media> = db::query!(
            "SELECT id, file, alt, width, height FROM media WHERE id IN (
                SELECT featured_media_id FROM entries WHERE status = 'publish' AND featured_media_id IS NOT NULL)"
        )
        .select_as()
        .await?;
        let authors: Vec<Author> = db::query!(
            "SELECT id, name FROM users WHERE id IN (SELECT author_id FROM entries WHERE status = 'publish')"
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
        let entry_terms: Vec<EntryTerm> = db::query!(
            "SELECT et.entry_id, et.term_id FROM entry_terms et
             JOIN terms t ON t.id = et.term_id WHERE t.taxonomy IN ('category', 'post_tag')"
        )
        .select_as()
        .await?;
        let months: Vec<EntryRow> = db::query!(
            "SELECT id, '' AS title, '' AS content, published_at FROM entries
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
            "SELECT id, title, content, published_at FROM entries
             WHERE type = 'wp_navigation' AND status = 'publish' ORDER BY id"
        )
        .select_as()
        .await?;

        let taxonomy_of: HashMap<i64, &str> = terms.iter().map(|t| (t.id, t.taxonomy.as_str())).collect();
        let mut terms_of: HashMap<(i64, &str), Vec<i64>> = HashMap::new();
        for row in entry_terms {
            if let Some(&taxonomy) = taxonomy_of.get(&row.term_id) {
                terms_of.entry((row.entry_id, taxonomy)).or_default().push(row.term_id);
            }
        }
        let featured: HashMap<i64, Media> = featured.into_iter().map(|m| (m.id, m)).collect();
        let comment_counts: HashMap<i64, i64> = db::query!(
            "SELECT entry_id, COUNT(*) AS count FROM comments WHERE status = 'approved' AND type = 'comment'
             GROUP BY entry_id"
        )
        .select_as::<CommentCount>()
        .await?
        .into_iter()
        .map(|row| (row.entry_id, row.count))
        .collect();
        let mut listed: Vec<Listed> = listed
            .into_iter()
            .map(|row| Listed {
                url: site.url(row.id, row.path.as_deref().unwrap_or_default()),
                date: row.published_at.map(|at| site.date(at)),
                datetime: row.published_at.map(|at| site.iso8601(at)),
                timestamp: row.published_at.map(|at| at.as_second()),
                words: words(&plain_text(&row.content), EXCERPT_WORDS).0,
                author: row.author_id,
                categories: terms_of.remove(&(row.id, "category")).unwrap_or_default(),
                tags: terms_of.remove(&(row.id, "post_tag")).unwrap_or_default(),
                featured: row
                    .featured_media_id
                    .and_then(|id| featured.get(&id))
                    .map(|m| Featured {
                        url: site.media_url(&m.file),
                        alt: m.alt.clone(),
                        width: m.width,
                        height: m.height,
                    }),
                comment_count: comment_counts.get(&row.id).copied().unwrap_or(0),
                id: row.id,
                parent: row.parent_id,
                menu_order: row.menu_order,
                title: row.title,
                excerpt: row.excerpt,
                kind: row.kind,
            })
            .collect();
        let mut pages: Vec<Listed> = listed.extract_if(.., |entry| entry.kind == "page").collect();
        pages.sort_by(|a, b| a.menu_order.cmp(&b.menu_order).then_with(|| a.title.cmp(&b.title)));

        // WordPress groups posts by month in the site's time zone.
        let mut by_month: Vec<(String, String, usize)> = Vec::new();
        for at in months.iter().filter_map(|row| row.published_at) {
            let local = site.local(at);
            let key = local.strftime("%Y/%m").to_string();
            match by_month.last_mut() {
                Some((last, _, count)) if *last == key => *count += 1,
                _ => by_month.push((key, local.strftime("%B %Y").to_string(), 1)),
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
                .map(|term| TermLink {
                    id: term.id,
                    name: term.name.clone(),
                    slug: term.slug.clone(),
                    url: site.path_url(&term_path(base, term.id, &slugs)),
                    parent: term.parent_id.filter(|id| slugs.contains_key(id)),
                    count: term.count,
                })
                .collect()
        };

        Ok(Self {
            name: site.name.clone(),
            tagline: site.tagline.clone(),
            front_page_id: site.front_page_id,
            posts: listed,
            pages,
            authors: authors.into_iter().map(|a| (a.id, a.name)).collect(),
            posts_per_page: site.posts_per_page,
            comment_depth: site.comment_depth,
            comments_newest_first: site.comments_newest_first,
            categories: term_links("category", &site.category_base),
            tags: term_links("post_tag", &site.tag_base),
            archives: by_month
                .into_iter()
                .map(|(path, label, count)| MonthLink {
                    label,
                    url: site.path_url(&format!("{}{path}", site.date_base)),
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
                        date: c.created_at.map(|at| site.date(at)),
                        datetime: c.created_at.map(|at| site.iso8601(at)),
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

/// HTML content as escaped text, without block comments, shortcodes or tags.
pub fn plain_text(html: &str) -> String {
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
