use laravel::console::{Console, command};
use laravel::time::ToSpan;

use crate::content::Entry;
use crate::http::handlers::entries;

/// Print a signed link to an entry, private ones included, for sharing it with
/// people who have no account. Anyone with the link can read the entry until it expires.
#[command("entries:share")]
pub async fn entries_share(
    /// The entry's ID.
    id: i64,
    /// How many days the link works.
    #[arg(long, default_value_t = 7)]
    days: i64,
    console: &mut Console,
) -> laravel::Result<()> {
    let Some(entry) = Entry::shareable(id).await? else {
        return Err(laravel::Error::msg(format!(
            "Entry {id} isn't published or private, or has no URL"
        )));
    };
    let url = laravel::url::temporary_signed_route(entries::shared, days.days(), id)?;
    let unit = if days == 1 { "day" } else { "days" };
    console.success(format!("A link to \"{}\" for {days} {unit}:", entry.title));
    console.line(url);
    Ok(())
}
