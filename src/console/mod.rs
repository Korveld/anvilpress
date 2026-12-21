mod create_user;
mod inspire;
mod unlock_user;

use laravel::schedule::{self, Schedule};

use crate::actions;
use crate::support::activity;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();

    schedule
        .call(publish_due)
        .name("publish-due")
        .every_minute()
        .without_overlapping();

    schedule.call(empty_trash).name("empty-trash").daily();

    schedule.call(prune_activity).name("prune-activity").daily();
}

async fn publish_due() -> laravel::Result<()> {
    actions::publishing::publish_due().await?;

    Ok(())
}

async fn empty_trash() -> laravel::Result<()> {
    actions::posts::empty_trash(actions::posts::TRASH_DAYS).await?;
    actions::pages::empty_trash(actions::posts::TRASH_DAYS).await?;

    Ok(())
}

async fn prune_activity() -> laravel::Result<()> {
    activity::prune(activity::KEEP_DAYS).await?;

    Ok(())
}
