use laravel::config::Section;
use laravel::console::{Console, command};
use laravel::time::{Timestamp, ToSpan};

use crate::activity::Activity;
use crate::config::ActivityLogConfig;

/// Delete activities older than ACTIVITY_LOG_KEEP_DAYS days.
#[command("activitylog:clean")]
pub async fn clean(
    /// Keep this many days of activities instead of ACTIVITY_LOG_KEEP_DAYS.
    #[arg(long)]
    days: Option<u32>,
    /// Clean only this log.
    #[arg(long)]
    log: Option<String>,
    /// Clean in production without asking first, as a scheduled run must.
    #[arg(long)]
    force: bool,
    config: Section<ActivityLogConfig>,
    console: &mut Console,
) -> laravel::Result<()> {
    let days = days.unwrap_or(config.keep_days);

    if days == 0 {
        return Err(laravel::Error::msg(
            "Refusing to delete every activity: keep at least 1 day.",
        ));
    }

    if laravel::config().app.env.is_production() && !force {
        let question = format!("Delete activities older than {days} days from the production database?");

        // Without a terminal, such as in a scheduled run, the answer is no.
        if !console.confirm(question).default(false).await? {
            return Err(laravel::Error::msg(
                "Not cleaning the activity log in production without --force.",
            ));
        }
    }

    let cutoff: Timestamp = (laravel::now() - i64::from(days).days()).into();
    let deleted = older_than(cutoff, log.as_deref()).await?;

    console.info(format!("Deleted {deleted} {} older than {days} days.", plural(deleted)));

    Ok(())
}

async fn older_than(cutoff: Timestamp, log: Option<&str>) -> laravel::Result<u64> {
    let mut query = Activity::query().filter(Activity::created_at.lt(cutoff));

    if let Some(log) = log {
        query = query.filter(Activity::log_name.eq(log));
    }

    query.delete().await
}

fn plural(count: u64) -> &'static str {
    if count == 1 { "activity" } else { "activities" }
}
