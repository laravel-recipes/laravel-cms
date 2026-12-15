//! WordPress's Categories screen: add, edit and delete categories, for users who
//! can manage them. The rules follow `wp_insert_term`, `wp_update_term` and
//! `wp_delete_term`, checked against a local WordPress 7.2.

use std::collections::HashMap;

use laravel::auth::Authenticated;
use laravel::db::{self, col, values};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;

use crate::content::{Site, pages, term_path};
use crate::http::handlers::admin_entries::{locked, slug};
use crate::models::User;

#[derive(db::FromRow, Serialize)]
struct Row {
    id: i64,
    name: String,
    slug: String,
    description: String,
    parent_id: Option<i64>,
    /// Published posts in it, not counting its subcategories, as WordPress counts.
    count: i64,
}

#[derive(db::FromRow, Serialize)]
struct Category {
    id: i64,
    name: String,
    slug: String,
    description: String,
    parent_id: Option<i64>,
}

/// Every category with its post count, the default one, and each one's archive URL.
pub async fn index(user: Authenticated<User>) -> laravel::Result<Page> {
    manager(&user)?;
    let site = Site::load().await?;
    let categories: Vec<Row> = db::query!(
        "SELECT t.id, t.name, t.slug, t.description, t.parent_id,
                (SELECT COUNT(*) FROM entry_terms et JOIN entries e ON e.id = et.entry_id
                 WHERE et.term_id = t.id AND e.type = 'post' AND e.status = 'publish') AS count
         FROM terms t WHERE t.taxonomy = 'category' ORDER BY t.name, t.id"
    )
    .select_as()
    .await?;
    let slugs: HashMap<i64, (&str, Option<i64>)> = categories
        .iter()
        .map(|c| (c.id, (c.slug.as_str(), c.parent_id)))
        .collect();
    // Archives exist only for categories with published posts, and only under pretty permalinks.
    let urls: HashMap<i64, String> = categories
        .iter()
        .filter(|c| site.pretty && c.count > 0)
        .map(|c| (c.id, site.path_url(&term_path(&site.category_base, c.id, &slugs))))
        .collect();
    Ok(inertia::render(
        "admin/Categories",
        props! {
            "categories" => categories,
            "urls" => urls,
            "default_category" => default_category().await?,
            "locked" => locked(),
        },
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct CategoryForm {
    #[validate(max_length(200))]
    name: Option<String>,
    /// Made from the name when left empty.
    #[validate(max_length(200))]
    slug: Option<String>,
    parent_id: Option<i64>,
    #[validate(max_length(65535))]
    description: Option<String>,
}

/// Adds a category, from this screen or the edit screen's "Add New Category". A
/// name already used under the same parent is refused, and the slug is made
/// unique as `wp_unique_term_slug` makes it, whether it was typed or made from the name.
pub async fn store(
    user: Authenticated<User>,
    Valid(form): Valid<CategoryForm>,
) -> laravel::Result<Json<serde_json::Value>> {
    manager(&user)?;
    if let Some(reason) = locked() {
        invalid!(name => reason);
    }
    let name = named(&form)?;
    let parent = parent(form.parent_id, None).await?;
    let under = parent.unwrap_or(0);
    let clash: Option<i64> = db::query!(
        "SELECT id FROM terms WHERE taxonomy = 'category' AND LOWER(name) = LOWER({name})
         AND COALESCE(parent_id, 0) = {under}"
    )
    .scalar()
    .await?;
    if clash.is_some() {
        invalid!(name => "A term with the name provided already exists with this parent.");
    }
    let typed = slug(form.slug.as_deref().unwrap_or_default());
    let base = if typed.is_empty() { slug(&name) } else { typed };
    let unique = unique_slug(&base, parent, None).await?;
    let description = form.description.unwrap_or_default();
    let id = db::table("terms")
        .insert_get_id(
            values! {
                taxonomy: "category", name: name.as_str(), slug: unique.as_str(),
                description: description.as_str(), parent_id: parent,
            },
            "id",
        )
        .await?;
    // A Categories block that shows empty categories lists it at once.
    pages::refresh().await?;
    Ok(Json(serde_json::json!({ "id": id, "name": name, "parent_id": parent })))
}

/// WordPress's Edit Category screen.
pub async fn edit(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Page> {
    manager(&user)?;
    let category = find(id).await?;
    // The parents it can take: any category but itself and those under it.
    let below = descendants(id).await?;
    let parents: Vec<Category> = db::query!(
        "SELECT id, name, slug, description, parent_id FROM terms WHERE taxonomy = 'category' ORDER BY name, id"
    )
    .select_as()
    .await?
    .into_iter()
    .filter(|c: &Category| c.id != id && !below.contains(&c.id))
    .collect();
    Ok(inertia::render(
        "admin/EditCategory",
        props! {
            "category" => category,
            "parents" => parents,
            "is_default" => default_category().await? == Some(id),
            "locked" => locked(),
        },
    ))
}

/// Renames a category, or changes its slug, parent or description. A typed slug
/// another category has is refused; an empty one is made from the name and made
/// unique. Unlike adding, WordPress lets two categories share a name here.
pub async fn update(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(form): Valid<CategoryForm>,
) -> laravel::Result<Redirect> {
    manager(&user)?;
    find(id).await?;
    if let Some(reason) = locked() {
        invalid!(name => reason);
    }
    let name = named(&form)?;
    let parent = parent(form.parent_id, Some(id)).await?;
    let typed = slug(form.slug.as_deref().unwrap_or_default());
    let unique = if typed.is_empty() {
        unique_slug(&slug(&name), parent, Some(id)).await?
    } else {
        let other: Option<i64> =
            db::query!("SELECT id FROM terms WHERE taxonomy = 'category' AND slug = {typed} AND id <> {id}")
                .scalar()
                .await?;
        if other.is_some() {
            invalid!(slug => format!("The slug “{typed}” is already in use by another term."));
        }
        typed
    };
    let before = category_paths().await?;
    db::table("terms")
        .filter(col("id").eq(id))
        .update(values! {
            name: name.as_str(), slug: unique.as_str(), parent_id: parent,
            description: form.description.unwrap_or_default(),
        })
        .await?;
    refile_posts(&before, None).await?;
    pages::refresh().await?;
    Ok(Redirect::back().with("status", "Category updated."))
}

/// Deletes a category, as `wp_delete_term` does: its subcategories move up to its
/// parent, posts left with no category go in the default one, and menu items
/// linking to it go, their own children moving up. The default can't be deleted.
pub async fn destroy(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    manager(&user)?;
    let category = find(id).await?;
    if let Some(reason) = locked() {
        invalid!(category => reason);
    }
    let default = default_category().await?;
    if default == Some(id) {
        invalid!(category => "The default category can't be deleted. Choose another default first.");
    }

    let before = category_paths().await?;
    db::table("terms")
        .filter(col("taxonomy").eq("category"))
        .filter(col("parent_id").eq(id))
        .update(values! { parent_id: category.parent_id })
        .await?;
    if let Some(default) = default {
        let orphans: Vec<(i64,)> = db::query!(
            "SELECT et.entry_id FROM entry_terms et WHERE et.term_id = {id} AND NOT EXISTS (
                 SELECT 1 FROM entry_terms other JOIN terms t ON t.id = other.term_id
                 WHERE other.entry_id = et.entry_id AND t.taxonomy = 'category' AND other.term_id <> {id})"
        )
        .select_as()
        .await?;
        for (entry,) in orphans {
            db::table("entry_terms")
                .insert(values! { entry_id: entry, term_id: default, position: 0 })
                .await?;
        }
    }
    db::table("entry_terms").filter(col("term_id").eq(id)).delete().await?;
    let items: Vec<(i64, Option<i64>)> =
        db::query!("SELECT id, parent_id FROM menu_items WHERE kind = 'term' AND target_id = {id}")
            .select_as()
            .await?;
    for (item, parent) in items {
        db::table("menu_items")
            .filter(col("parent_id").eq(item))
            .update(values! { parent_id: parent })
            .await?;
        db::table("menu_items").filter(col("id").eq(item)).delete().await?;
    }
    db::table("terms").filter(col("id").eq(id)).delete().await?;
    refile_posts(&before, None).await?;
    pages::refresh().await?;
    Ok(Redirect::to("/admin/categories").with("status", "Category deleted."))
}

/// Each category's slug path, with its parents' slugs first, as `news/local`:
/// what WordPress puts in place of `%category%`.
pub(crate) async fn category_paths() -> laravel::Result<HashMap<i64, String>> {
    let rows: Vec<(i64, String, Option<i64>)> =
        db::query!("SELECT id, slug, parent_id FROM terms WHERE taxonomy = 'category'")
            .select_as()
            .await?;
    let slugs: HashMap<i64, (&str, Option<i64>)> =
        rows.iter().map(|(id, slug, p)| (*id, (slug.as_str(), *p))).collect();
    // `term_path` puts its base first, so an empty base leaves a leading slash to trim.
    Ok(rows
        .iter()
        .map(|(id, ..)| (*id, term_path("", *id, &slugs).trim_start_matches('/').to_owned()))
        .collect())
}

/// Follows a change to categories into posts' URLs, as WordPress's permalinks do
/// under a structure with `%category%`. A post whose path holds one category's
/// slug path, as `before` had it, takes that category's path now; when it's no
/// longer in that category, as after a delete, it takes the category WordPress
/// would pick, its lowest, else the default. Each old URL redirects to the new
/// one with a 301, as WordPress's canonical redirect sends it. Paths that hold no category's path, such as ones a plugin made, stay as
/// they are. `only` limits it to one post, such as the one just saved.
pub(crate) async fn refile_posts(before: &HashMap<i64, String>, only: Option<i64>) -> laravel::Result<()> {
    let structure: Option<serde_json::Value> =
        db::query!("SELECT value FROM settings WHERE key = 'permalink_structure'")
            .scalar()
            .await?;
    let structure = structure
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default();
    let segments: Vec<&str> = structure.trim_matches('/').split('/').collect();
    let Some(at) = segments.iter().position(|s| *s == "%category%") else {
        return Ok(());
    };
    let after_count = segments.len() - at - 1;
    let after = category_paths().await?;
    let by_path: HashMap<&str, i64> = before.iter().map(|(id, path)| (path.as_str(), *id)).collect();
    let default = default_category().await?;
    let site = Site::load().await?;

    let posts: Vec<(i64, String)> = db::query!("SELECT id, path FROM entries WHERE type = 'post' AND path IS NOT NULL")
        .select_as()
        .await?;
    let filed: Vec<(i64, i64)> = db::query!(
        "SELECT et.entry_id, et.term_id FROM entry_terms et JOIN terms t ON t.id = et.term_id
         WHERE t.taxonomy = 'category' ORDER BY et.term_id"
    )
    .select_as()
    .await?;
    for (id, path) in posts.into_iter().filter(|(id, ..)| only.is_none_or(|only| only == *id)) {
        let parts: Vec<&str> = path.split('/').collect();
        if parts.len() <= at + after_count {
            continue;
        }
        let middle = parts[at..parts.len() - after_count].join("/");
        let Some(&was) = by_path.get(middle.as_str()) else {
            continue;
        };
        let mut categories = filed.iter().filter(|(entry, _)| *entry == id).map(|(_, term)| *term);
        let now = match after.get(&was) {
            Some(_) if filed.contains(&(id, was)) => Some(was),
            _ => categories.next().or(default),
        };
        let Some(category) = now.and_then(|c| after.get(&c)).filter(|p| **p != middle) else {
            continue;
        };
        let moved = [&parts[..at], &[category.as_str()], &parts[parts.len() - after_count..]]
            .concat()
            .join("/");
        db::table("entries")
            .filter(col("id").eq(id))
            .update(values! { path: moved.as_str() })
            .await?;
        redirect(&site.url(id, &path), &site.url(id, &moved)).await?;
    }
    Ok(())
}

/// Sends `from` to `to` with a 301. Redirects that led to `from` now lead to `to`,
/// and one from `to` goes, since redirects are matched before pages and `to` is live again.
async fn redirect(from: &str, to: &str) -> laravel::Result<()> {
    let same = |a: &str, b: &str| a.trim_end_matches('/').eq_ignore_ascii_case(b.trim_end_matches('/'));
    let rules: Vec<(i64, String, String)> = db::query!("SELECT id, source, target FROM redirects WHERE regex = false")
        .select_as()
        .await?;
    for (rule, source, target) in rules {
        if same(&source, to) || same(&source, from) {
            db::table("redirects").filter(col("id").eq(rule)).delete().await?;
        } else if same(&target, from) {
            db::table("redirects")
                .filter(col("id").eq(rule))
                .update(values! { target: to })
                .await?;
        }
    }
    db::table("redirects")
        .insert(values! { source: from, target: to, status_code: 301, regex: false, enabled: true })
        .await?;
    Ok(())
}

/// The site's default category, which posts saved with none go in: WordPress's
/// `default_category`, stored as the category's ID here.
pub(crate) async fn default_category() -> laravel::Result<Option<i64>> {
    let setting: Option<serde_json::Value> = db::query!("SELECT value FROM settings WHERE key = 'default_category'")
        .scalar()
        .await?;
    let Some(id) = setting.and_then(|v| v.as_str().and_then(|id| id.parse::<i64>().ok())) else {
        return Ok(None);
    };
    db::query!("SELECT id FROM terms WHERE id = {id} AND taxonomy = 'category'")
        .scalar()
        .await
}

/// WordPress's `manage_categories`: administrators and editors.
pub(crate) fn can_manage(user: &User) -> bool {
    matches!(user.role.as_str(), "administrator" | "editor")
}

fn manager(user: &User) -> laravel::Result<()> {
    if !can_manage(user) {
        laravel::abort!(403);
    }
    Ok(())
}

async fn find(id: i64) -> laravel::Result<Category> {
    let category: Option<Category> = db::query!(
        "SELECT id, name, slug, description, parent_id FROM terms WHERE id = {id} AND taxonomy = 'category'"
    )
    .select_one_as()
    .await?;
    match category {
        Some(category) => Ok(category),
        None => laravel::abort!(404),
    }
}

/// The trimmed name, which must have a letter or number to make a slug from.
fn named(form: &CategoryForm) -> laravel::Result<String> {
    let name = form.name.as_deref().unwrap_or_default().trim().to_owned();
    if name.is_empty() {
        invalid!(name => "A name is required for this term.");
    }
    if slug(&name).is_empty() {
        invalid!(name => "A category name needs at least one letter or number.");
    }
    Ok(name)
}

/// A chosen parent, which must be another category and not one under `of`.
async fn parent(parent: Option<i64>, of: Option<i64>) -> laravel::Result<Option<i64>> {
    let Some(parent) = parent.filter(|p| *p > 0) else {
        return Ok(None);
    };
    let found: Option<i64> = db::query!("SELECT id FROM terms WHERE id = {parent} AND taxonomy = 'category'")
        .scalar()
        .await?;
    let looped = match of {
        Some(of) => of == parent || descendants(of).await?.contains(&parent),
        None => false,
    };
    if found.is_none() || looped {
        invalid!(parent_id => "Choose a parent from the list.");
    }
    Ok(Some(parent))
}

/// The categories under `id`, at any depth.
async fn descendants(id: i64) -> laravel::Result<Vec<i64>> {
    let all: Vec<(i64, Option<i64>)> = db::query!("SELECT id, parent_id FROM terms WHERE taxonomy = 'category'")
        .select_as()
        .await?;
    let mut found = vec![id];
    let mut index = 0;
    while index < found.len() {
        let current = found[index];
        found.extend(all.iter().filter(|(_, p)| *p == Some(current)).map(|(c, _)| *c));
        index += 1;
    }
    found.remove(0);
    Ok(found)
}

/// A category slug no other category has: WordPress's `wp_unique_term_slug`
/// first adds each parent's slug in turn, nearest first, then `-2`, `-3` and on.
/// `except` is the category being edited, whose own slug doesn't count.
async fn unique_slug(base: &str, parent: Option<i64>, except: Option<i64>) -> laravel::Result<String> {
    let except = except.unwrap_or(0);
    let taken = |slug: String| async move {
        let found: Option<i64> =
            db::query!("SELECT id FROM terms WHERE taxonomy = 'category' AND slug = {slug} AND id <> {except}")
                .scalar()
                .await?;
        laravel::Result::<bool>::Ok(found.is_some())
    };
    let mut slug = base.to_owned();
    if !taken(slug.clone()).await? {
        return Ok(slug);
    }
    let mut next = parent;
    while let Some(parent) = next {
        let row: Option<(String, Option<i64>)> = db::query!("SELECT slug, parent_id FROM terms WHERE id = {parent}")
            .select_one_as()
            .await?;
        let Some((parent_slug, grandparent)) = row else { break };
        slug = format!("{slug}-{parent_slug}");
        if !taken(slug.clone()).await? {
            return Ok(slug);
        }
        next = grandparent;
    }
    let mut number = 2;
    while taken(format!("{slug}-{number}")).await? {
        number += 1;
    }
    Ok(format!("{slug}-{number}"))
}
