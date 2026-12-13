use laravel::console::{Console, command};
use laravel::db::{self, col};
use laravel::http::client;
use laravel::storage;

use crate::http::handlers::media::{DISK, Stored, resized_copies};

#[derive(db::FromRow)]
struct Setting {
    #[db(json)]
    value: serde_json::Value,
}

/// Copy imported media files, with the resized copies WordPress made of images, from WordPress's uploads folder to the media disk,
/// skipping files already there. Run it before cutover, while WordPress still
/// answers on its own address, and again just before DNS moves. Safe to run again.
#[command("media:copy")]
pub async fn media_copy(
    /// Where the files are, such as `https://old.example.com/wp-content/uploads`.
    /// Defaults to the uploads folder under WordPress's home address.
    #[arg(long)]
    from: Option<String>,
    console: &mut Console,
) -> laravel::Result<()> {
    let from = match from {
        Some(from) => from,
        None => {
            let home: Vec<Setting> = db::table("settings")
                .select(["value"])
                .filter(col("key").eq("home"))
                .get()
                .await?;
            let home = home
                .first()
                .and_then(|s| s.value.as_str())
                .unwrap_or_default()
                .to_owned();
            if home.is_empty() {
                console.error("WordPress's home address isn't imported; pass --from");
                return Ok(());
            }
            format!("{}/wp-content/uploads", home.trim_end_matches('/'))
        }
    };
    let disk = storage::disk(DISK)?;
    let items: Vec<Stored> = db::table("media")
        .select(["file", "sizes"])
        .order_by(col("id"))
        .get()
        .await?;
    let files: Vec<String> = items
        .iter()
        .flat_map(|item| std::iter::once(item.file.clone()).chain(resized_copies(item)))
        .collect();
    let (mut copied, mut present, mut failed) = (0, 0, 0);
    for file in &files {
        if disk.exists(file).await? {
            present += 1;
            continue;
        }
        let url = format!("{}/{}", from.trim_end_matches('/'), file);
        let result = async {
            let response = client::get(&url).ensure_successful().stream().await?;
            disk.write_stream(file, response.chunks()).await
        }
        .await;
        match result {
            Ok(_) => copied += 1,
            Err(error) => {
                failed += 1;
                console.warn(format!("  {url}: {error}"));
            }
        }
    }
    console.success(format!(
        "Copied {copied} media files from {from}; {present} were already copied and {failed} failed"
    ));
    Ok(())
}
