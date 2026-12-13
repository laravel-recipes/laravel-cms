use laravel::db::{Builder, col};
use laravel::model::model;
use laravel::search::Searchable;

/// An entry as the public site's search finds it: a published post or page.
///
/// On the default `database` engine, search reads the `entries` table through its
/// full-text index. Setting `SEARCH_ENGINE` to Meilisearch, Typesense or
/// Turbopuffer moves it to that service, and the importer keeps the index in sync.
#[model(table = "entries", searchable)]
pub struct Entry {
    pub id: i64,
    #[search(full_text, weight = 3)]
    pub title: String,
    #[search(full_text)]
    pub excerpt: String,
    #[search(full_text)]
    pub content: String,
}

impl Searchable for Entry {
    fn indexed(query: Builder<Self>) -> Builder<Self> {
        query
            .filter(col("status").eq("publish"))
            .filter(col("type").is_in(["post", "page"]))
            .filter(!col("path").is_null())
    }
}
