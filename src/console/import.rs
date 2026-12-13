use laravel::console::{Console, command};
use laravel::db::{self, values};

use crate::config::services::WordPress;
use crate::content::pages;
use crate::wordpress::{database, import, rest};

/// Import a WordPress site's content, over its REST API when `WORDPRESS_URL`,
/// `WORDPRESS_USERNAME` and `WORDPRESS_APP_PASSWORD` are set, otherwise from the
/// `wordpress` database connection. Safe to run again: records keep their
/// WordPress IDs and are updated in place.
#[command("wp:import")]
pub async fn wp_import(
    /// The WordPress site's table prefix, when reading its database.
    #[arg(long, default_value = "wp_")]
    prefix: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let started = laravel::now();
    let wordpress = laravel::config().section::<WordPress>().clone();
    // After cutover nothing is set, and the scheduled import has nothing to do.
    if !wordpress.is_source() {
        console.line("No WordPress site to import: WORDPRESS_URL and WORDPRESS_DATABASE_URL are empty");
        return Ok(());
    }
    let snapshot = match (&wordpress.url, &wordpress.username, &wordpress.app_password) {
        (Some(url), Some(username), Some(password)) if !url.is_empty() => rest::read(url, username, password).await?,
        _ => database::read(&prefix).await?,
    };
    let report = import::run(snapshot).await?;
    let json = serde_json::to_string_pretty(&report).map_err(|e| laravel::Error::msg(e.to_string()))?;

    db::table("imports")
        .insert(values! {
            source: report.source.as_str(), report: serde_json::to_value(&report).map_err(|e| laravel::Error::msg(e.to_string()))?,
            started_at: started.clone(), finished_at: laravel::now(),
        })
        .await?;
    let file = format!("storage/app/imports/{}.json", started.timestamp().as_second());
    tokio::fs::create_dir_all("storage/app/imports").await?;
    tokio::fs::write(&file, &json).await?;

    console.success(format!("Imported {}", report.source));
    for (what, count) in &report.imported {
        console.line(format!("  {what}: {count}"));
    }
    let list = |title: &str, items: Vec<String>, console: &mut Console| {
        if !items.is_empty() {
            console.warn(title);
            for item in items {
                console.line(format!("  {item}"));
            }
        }
    };
    list(
        "Types without a template:",
        counts(&report.types_without_template),
        console,
    );
    list("Unknown taxonomies:", counts(&report.unknown_taxonomies), console);
    list(
        "Meta keys kept in `fields`:",
        counts(&report.unmapped_meta_keys),
        console,
    );
    list(
        "Password-protected, imported as private (share with signed links):",
        report
            .password_protected
            .iter()
            .map(|(id, title)| format!("{id}: {title}"))
            .collect(),
        console,
    );
    let unrendered = |usages: &std::collections::BTreeMap<String, import::Usage>| {
        usages
            .iter()
            .filter(|(_, u)| !u.native)
            .map(|(name, u)| format!("{name}: {} uses in entries {:?}", u.uses, u.entry_ids))
            .collect()
    };
    list("Blocks with no renderer:", unrendered(&report.blocks), console);
    list("Shortcodes with no renderer:", unrendered(&report.shortcodes), console);
    list(
        "Plugins:",
        report
            .plugins
            .iter()
            .map(|p| format!("{}: {}", p.plugin, p.status))
            .collect(),
        console,
    );
    list(
        "Removed because WordPress no longer has them:",
        report
            .removed
            .iter()
            .map(|(what, count)| format!("{what}: {count}"))
            .collect(),
        console,
    );
    list("Notes:", report.notes.clone(), console);
    console.line(format!("Full report: {file}"));

    // Editors publish in WordPress, so each import is when pages change.
    let refresh = pages::refresh().await?;
    super::pages::report(&refresh, console);
    Ok(())
}

fn counts(map: &std::collections::BTreeMap<String, usize>) -> Vec<String> {
    map.iter().map(|(name, count)| format!("{name} ({count})")).collect()
}
