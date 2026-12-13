mod entries;
mod import;
mod inspire;
mod media;
mod pages;

use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
    // Keeps the CMS's copy current while editors still work in WordPress.
    schedule.command("wp:import").every_minute().without_overlapping();
    // Sends purges held back because Laravel Cloud drops a repeat within a minute.
    schedule.command("pages:purge").every_minute().without_overlapping();
}
