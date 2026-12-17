//! Changing an activity before it is saved: per model, per activity, and for the whole app.

mod common;

use common::Post;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use laravel_rust_activity_log::{Activity, ActivityLogServiceProvider, HasActivity, LogOptions, activity};
use serde_json::json;

fn with_hooks() -> Application {
    common::configure_with(
        ActivityLogServiceProvider::new()
            .log_with(
                LogOptions::<Post>::new()
                    .tap(|draft, post| draft.set_property("title_length", post.title.len()))
                    .describe(|event, _| format!("{event} (:properties.title_length chars, :properties.source)")),
            )
            .before_logging(|draft| draft.set_property("source", "web"))
            .before_logging(|draft| {
                if draft.event.as_deref() == Some("ping") {
                    draft.log_name = "pings".to_owned();
                }
            }),
    )
    .create()
}

#[laravel::test(app = with_hooks)]
async fn a_models_tap_sees_the_model(_app: Application) -> laravel::Result<()> {
    let post = common::post("Hello").await?;

    let activity = post.activities().first().await?.expect("an activity");

    assert_eq!(activity.property::<usize>("title_length"), Some(5));

    Ok(())
}

#[laravel::test(app = with_hooks)]
async fn app_hooks_run_for_every_activity_in_order(_app: Application) -> laravel::Result<()> {
    let post = common::post("Hello").await?;
    let ping = activity().event("ping").log("Ping").await?.expect("an activity");

    let created = post.activities().first().await?.expect("an activity");

    assert_eq!(created.property::<String>("source").as_deref(), Some("web"));
    assert_eq!(ping.property::<String>("source").as_deref(), Some("web"));
    assert_eq!(ping.log_name, "pings");

    Ok(())
}

#[laravel::test(app = with_hooks)]
async fn placeholders_are_filled_in_after_the_hooks_run(_app: Application) -> laravel::Result<()> {
    let mut post = common::post("Hello").await?;
    update!(post { title: "Hi" }).await?;

    let descriptions: Vec<String> = post
        .activities()
        .get()
        .await?
        .into_iter()
        .map(|a| a.description)
        .collect();

    assert_eq!(descriptions, ["updated (2 chars, web)", "created (5 chars, web)"]);

    Ok(())
}

#[laravel::test(app = with_hooks)]
async fn an_activitys_own_tap_runs_before_the_app_hooks(_app: Application) -> laravel::Result<()> {
    let activity = activity()
        .tap(|draft| {
            draft.set_property("source", "import");
            draft.description = "Tapped".to_owned();
        })
        .log("Original")
        .await?
        .expect("an activity");

    assert_eq!(activity.description, "Tapped");
    assert_eq!(activity.property::<String>("source").as_deref(), Some("web"));

    Ok(())
}

#[laravel::test(app = common::create)]
async fn created_at_backdates_an_activity(_app: Application) -> laravel::Result<()> {
    let then: Timestamp = (laravel::now() - 30.days()).into();

    let saved = activity().created_at(then).log("Imported").await?.expect("an activity");
    let stored = Activity::find(saved.id).await?.expect("the activity");

    assert!(stored.created_at < (laravel::now() - 29.days()).into());

    Ok(())
}

#[laravel::test(app = common::create)]
async fn with_changes_records_a_change_by_hand(_app: Application) -> laravel::Result<()> {
    let post = common::post("Hello").await?;

    let activity = activity()
        .performed_on(&post)
        .event("renamed")
        .with_changes(json!({ "title": "Hi" }), json!({ "title": "Hello" }))
        .log("Renamed")
        .await?
        .expect("an activity");

    assert_eq!(activity.attributes(), json!({ "title": "Hi" }).as_object());
    assert_eq!(activity.old(), json!({ "title": "Hello" }).as_object());
    assert_eq!(activity.changes().len(), 1);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn with_changes_leaves_out_an_empty_side(_app: Application) -> laravel::Result<()> {
    let activity = activity()
        .with_changes(json!({ "title": "New" }), ())
        .log("Added")
        .await?
        .expect("an activity");

    assert!(activity.old().is_none());
    assert_eq!(activity.attributes(), json!({ "title": "New" }).as_object());

    Ok(())
}
