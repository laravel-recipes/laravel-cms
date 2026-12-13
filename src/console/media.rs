use laravel::console::{Console, command};
use laravel::db::{self, col};
use laravel::http::client;
use laravel::storage;

use crate::http::handlers::media::DISK;

#[derive(db::FromRow)]
struct Setting {
    #[db(json)]
    value: serde_json::Value,
}

#[derive(db::FromRow)]
struct File {
    file: String,
}

/// Copy imported media files from WordPress's uploads folder to the media disk,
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
    let files: Vec<File> = db::query!("SELECT file FROM media ORDER BY id").select_as().await?;
    let (mut copied, mut failed) = (0, 0);
    for File { file } in &files {
        if disk.exists(file).await? {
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
        "Copied {copied} of {} media files from {from}; {failed} failed",
        files.len()
    ));
    Ok(())
}
