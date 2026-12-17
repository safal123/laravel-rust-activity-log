//! The options that decide what an update logs.

mod common;

use common::Post;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel_rust_activity_log::{ActivityLogServiceProvider, HasActivity, LogOptions};
use serde_json::json;

fn all_columns() -> Application {
    common::create_logging_posts_with(LogOptions::new().log_all_columns().except(["body"]))
}

fn empty_changes() -> Application {
    common::create_logging_posts_with(LogOptions::new().only(["title"]).log_empty_changes())
}

fn skipping_views() -> Application {
    common::create_logging_posts_with(LogOptions::new().skip_if_only_changed(["views"]))
}

#[laravel::test(app = all_columns)]
async fn log_all_columns_stores_the_whole_record(_app: Application) -> laravel::Result<()> {
    let mut post = common::post("Hello").await?;
    update!(post { title: "Goodbye" }).await?;

    let activity = post.activities().first().await?.expect("an activity");
    let attributes = activity.attributes().expect("attributes");

    assert_eq!(attributes["title"], json!("Goodbye"));
    assert_eq!(attributes["views"], json!(0));
    assert_eq!(attributes["id"], json!(post.id));
    assert!(!attributes.contains_key("body"), "excepted columns stay out");
    assert!(!attributes.contains_key("updated_at"));
    assert_eq!(activity.old().expect("old")["title"], json!("Hello"));
    assert_eq!(activity.changes().len(), 1, "only the title changed");

    Ok(())
}

#[laravel::test(app = empty_changes)]
async fn log_empty_changes_logs_an_update_with_nothing_logged_in_it(_app: Application) -> laravel::Result<()> {
    let mut post = common::post("Hello").await?;
    update!(post { views: 5 }).await?;

    let activity = post.activities().first().await?.expect("an activity");

    assert_eq!(activity.event.as_deref(), Some("updated"));
    assert_eq!(activity.attributes(), json!({}).as_object());
    assert!(activity.changes().is_empty());

    Ok(())
}

#[laravel::test(app = skipping_views)]
async fn skip_if_only_changed_skips_an_update_of_only_those_columns(_app: Application) -> laravel::Result<()> {
    let mut post = common::post("Hello").await?;
    update!(post { views: 5 }).await?;

    assert_eq!(post.activities().count().await?, 1, "only the create");

    Ok(())
}

#[laravel::test(app = skipping_views)]
async fn skip_if_only_changed_still_logs_them_with_other_changes(_app: Application) -> laravel::Result<()> {
    let mut post = common::post("Hello").await?;
    update!(post {
        title: "Goodbye",
        views: 5
    })
    .await?;

    let activity = post.activities().first().await?.expect("an activity");

    assert_eq!(
        activity.attributes(),
        json!({ "title": "Goodbye", "views": 5 }).as_object()
    );

    Ok(())
}

#[laravel::test]
async fn skipping_a_column_the_model_does_not_have_stops_the_boot() {
    let error = common::configure_with(
        ActivityLogServiceProvider::new().log_with(LogOptions::<Post>::new().skip_if_only_changed(["last_seen"])),
    )
    .create()
    .boot()
    .await
    .expect_err("an unknown column");

    assert!(error.to_string().contains("Post has no column `last_seen`"), "{error}");
}
