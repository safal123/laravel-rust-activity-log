mod common;

use laravel::model::create;
use laravel::testing::TestCommandResult;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use laravel_rust_activity_log::{Activity, ActivityLogServiceProvider};
use serde_json::json;

async fn activity_aged(days: i64, log_name: &str) -> laravel::Result<Activity> {
    let created_at: Timestamp = (laravel::now() - days.days()).into();

    create!(Activity {
        log_name,
        description: format!("{days} days old"),
        properties: json!({}),
        created_at,
    })
    .await
}

async fn descriptions() -> laravel::Result<Vec<String>> {
    Ok(Activity::query()
        .order_by(Activity::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|a| a.description)
        .collect())
}

#[laravel::test(app = common::create)]
async fn it_deletes_activities_older_than_the_kept_days(app: Application) -> laravel::Result<()> {
    activity_aged(400, "default").await?;
    activity_aged(10, "default").await?;

    app.command("activitylog:clean")
        .await
        .assert_successful()
        .assert_error_output_contains("Deleted 1 activity older than 365 days.");

    assert_eq!(descriptions().await?, ["10 days old"]);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn days_overrides_the_kept_days(app: Application) -> laravel::Result<()> {
    activity_aged(400, "default").await?;
    activity_aged(10, "default").await?;
    activity_aged(1, "default").await?;

    app.command("activitylog:clean --days 5")
        .await
        .assert_successful()
        .assert_error_output_contains("Deleted 2 activities older than 5 days.");

    assert_eq!(descriptions().await?, ["1 days old"]);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn log_cleans_only_that_log(app: Application) -> laravel::Result<()> {
    activity_aged(400, "orders").await?;
    activity_aged(400, "default").await?;

    app.command("activitylog:clean --log orders").await.assert_successful();

    let remaining: Vec<_> = Activity::query().get().await?.into_iter().map(|a| a.log_name).collect();

    assert_eq!(remaining, ["default"]);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn zero_days_is_refused(app: Application) -> laravel::Result<()> {
    activity_aged(400, "default").await?;

    app.command("activitylog:clean --days 0").await.assert_failed();

    assert_eq!(Activity::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn nothing_to_clean_says_so(app: Application) -> laravel::Result<()> {
    app.command("activitylog:clean")
        .await
        .assert_successful()
        .assert_error_output_contains("Deleted 0 activities");

    Ok(())
}

#[laravel::test]
async fn the_kept_days_come_from_the_config() -> laravel::Result<()> {
    let app = common::configure().with_env("ACTIVITY_LOG_KEEP_DAYS", "30").create();

    app.scope(async || {
        activity_aged(40, "default").await?;
        activity_aged(20, "default").await?;

        Ok::<_, laravel::Error>(())
    })
    .await?;

    app.command("activitylog:clean").await.assert_successful();

    app.scope(async || {
        assert_eq!(descriptions().await?, ["20 days old"]);

        Ok(())
    })
    .await
}

/// Runs `command` in a production app with one year-old activity, answering its confirmation
/// with `confirm` when given, and returns its result and how many activities are left.
///
/// The framework only refreshes a database in the `testing` environment, so this app gets a
/// database file of its own and migrates it.
async fn in_production(command: &str, confirm: Option<bool>) -> laravel::Result<(TestCommandResult, u64)> {
    let file = std::env::temp_dir().join(format!("activity-log-{}.sqlite", laravel::str::uuid7()));
    let database_url = format!("sqlite://{}?mode=rwc", file.display());
    let app = common::configure_on(&database_url, ActivityLogServiceProvider::new())
        .with_env("APP_ENV", "production")
        .create();

    app.command("migrate --force").await.assert_successful();
    app.scope(async || {
        assert!(laravel::config().app.env.is_production());
        activity_aged(400, "default").await?;

        Ok::<_, laravel::Error>(())
    })
    .await?;

    let mut pending = app.command(command);
    if let Some(answer) = confirm {
        pending = pending.expects_confirmation(
            "Delete activities older than 365 days from the production database?",
            answer,
        );
    }
    let result = pending.await;
    let remaining = app.scope(async || Activity::query().count().await).await;

    drop(app);
    let _ = std::fs::remove_file(&file);

    Ok((result, remaining?))
}

#[laravel::test]
async fn in_production_it_cleans_nothing_without_force() -> laravel::Result<()> {
    let (result, remaining) = in_production("activitylog:clean", None).await?;

    result
        .assert_failed()
        .assert_error_output_contains("Not cleaning the activity log in production without --force.");
    assert_eq!(remaining, 1);

    Ok(())
}

#[laravel::test]
async fn in_production_force_cleans_without_asking() -> laravel::Result<()> {
    let (result, remaining) = in_production("activitylog:clean --force", None).await?;

    result.assert_successful();
    assert_eq!(remaining, 0);

    Ok(())
}

#[laravel::test]
async fn in_production_answering_yes_cleans() -> laravel::Result<()> {
    let (result, remaining) = in_production("activitylog:clean", Some(true)).await?;

    result.assert_successful();
    assert_eq!(remaining, 0);

    Ok(())
}

#[laravel::test]
async fn in_production_answering_no_cleans_nothing() -> laravel::Result<()> {
    let (result, remaining) = in_production("activitylog:clean", Some(false)).await?;

    result.assert_failed();
    assert_eq!(remaining, 1);

    Ok(())
}
