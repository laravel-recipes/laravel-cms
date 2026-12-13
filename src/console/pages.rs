use laravel::console::{Console, command};

use crate::content::pages::{self, Refresh};

/// Render every public page, store the ones that changed, and purge their copies
/// from Laravel Cloud's edge cache. Run it after a deploy changes the templates.
#[command("pages:render")]
pub async fn pages_render(console: &mut Console) -> laravel::Result<()> {
    let refresh = pages::refresh().await?;
    report(&refresh, console);
    Ok(())
}

pub fn report(refresh: &Refresh, console: &mut Console) {
    console.success(format!(
        "Rendered {} pages: {} changed, {} removed",
        refresh.rendered,
        refresh.changed.len(),
        refresh.removed.len()
    ));
    for path in &refresh.changed {
        console.line(format!("  changed {path}"));
    }
    for path in &refresh.removed {
        console.line(format!("  removed {path}"));
    }
}

/// Purge the pages still waiting for it from Laravel Cloud's edge cache, such as
/// ones held back because the same purge went out less than a minute ago.
#[command("pages:purge")]
pub async fn pages_purge(console: &mut Console) -> laravel::Result<()> {
    pages::purge_pending().await?;
    console.success("Sent the pending edge cache purges");
    Ok(())
}
