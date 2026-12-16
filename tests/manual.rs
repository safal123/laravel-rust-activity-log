mod common;

use laravel::testing::prelude::*;
use laravel_rust_activity_log::{Activity, activity, caused_by, without_logging};
use serde::Serialize;
use serde_json::json;

#[laravel::test(app = common::create)]
async fn an_activity_is_logged_with_its_description(_app: Application) -> laravel::Result<()> {
    let activity = activity().log("Cleared the cache").await?.expect("an activity");

    assert_eq!(activity.description, "Cleared the cache");
    assert_eq!(activity.log_name, "default");
    assert_eq!(activity.event, None);
    assert_eq!(activity.subject_type, None);
    assert_eq!(activity.causer_type, None);
    assert_eq!(activity.batch_uuid, None);
    assert_eq!(activity.properties, json!({}));
    assert_eq!(Activity::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn in_log_and_event_are_stored(_app: Application) -> laravel::Result<()> {
    let activity = activity()
        .in_log("orders")
        .event("exported")
        .log("Exported")
        .await?
        .expect("an activity");

    assert_eq!(activity.log_name, "orders");
    assert_eq!(activity.event.as_deref(), Some("exported"));

    Ok(())
}

#[laravel::test(app = common::create)]
async fn performed_on_stores_the_subject(_app: Application) -> laravel::Result<()> {
    let post = common::post("Hello").await?;

    let activity = activity()
        .performed_on(&post)
        .log("Shared")
        .await?
        .expect("an activity");

    assert_eq!(activity.subject_type.as_deref(), Some("post"));
    assert_eq!(activity.subject_id, Some(post.id.to_string()));

    Ok(())
}

#[laravel::test(app = common::create)]
async fn caused_by_stores_the_causer(_app: Application) -> laravel::Result<()> {
    let user = common::user("Taylor").await?;

    let activity = activity()
        .caused_by(&user)
        .log("Signed in")
        .await?
        .expect("an activity");

    assert_eq!(activity.causer_type.as_deref(), Some("user"));
    assert_eq!(activity.causer_id, Some(user.id.to_string()));

    Ok(())
}

#[laravel::test(app = common::create)]
async fn caused_by_nobody_ignores_the_current_causer(_app: Application) -> laravel::Result<()> {
    let user = common::user("Taylor").await?;

    let activity = caused_by(&user, activity().caused_by_nobody().log("Nightly report"))
        .await?
        .expect("an activity");

    assert_eq!(activity.causer_type, None);
    assert_eq!(activity.causer_id, None);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn with_property_stores_each_value(_app: Application) -> laravel::Result<()> {
    let activity = activity()
        .with_property("format", "csv")
        .with_property("rows", 120)
        .log("Exported")
        .await?
        .expect("an activity");

    assert_eq!(activity.properties, json!({ "format": "csv", "rows": 120 }));
    assert_eq!(activity.property::<u32>("rows"), Some(120));
    assert_eq!(activity.property::<u32>("format"), None);
    assert_eq!(activity.property::<String>("missing"), None);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn with_properties_merges_a_structs_fields(_app: Application) -> laravel::Result<()> {
    #[derive(Serialize)]
    struct Export {
        format: &'static str,
        rows: u32,
    }

    let activity = activity()
        .with_property("by", "admin")
        .with_properties(Export { format: "csv", rows: 3 })
        .log("Exported")
        .await?
        .expect("an activity");

    assert_eq!(
        activity.properties,
        json!({ "by": "admin", "format": "csv", "rows": 3 })
    );

    Ok(())
}

#[laravel::test(app = common::create)]
async fn with_properties_keeps_a_value_that_is_not_an_object(_app: Application) -> laravel::Result<()> {
    let activity = activity()
        .with_properties([1, 2, 3])
        .log("Picked")
        .await?
        .expect("an activity");

    assert_eq!(activity.properties, json!({ "value": [1, 2, 3] }));

    let activity = activity_without_properties().await?;

    assert_eq!(activity.properties, json!({}));

    Ok(())
}

async fn activity_without_properties() -> laravel::Result<Activity> {
    Ok(activity()
        .with_properties(None::<u8>)
        .log("Nothing")
        .await?
        .expect("an activity"))
}

#[laravel::test(app = common::create)]
async fn nothing_is_logged_without_logging(_app: Application) -> laravel::Result<()> {
    let logged = without_logging(activity().log("Seeded")).await?;

    assert!(logged.is_none());
    assert_eq!(Activity::query().count().await?, 0);

    let logged = activity().log("After the pause").await?;

    assert!(logged.is_some(), "logging resumes after without_logging");

    Ok(())
}

#[laravel::test]
async fn nothing_is_logged_when_the_activity_log_is_off() -> laravel::Result<()> {
    let app = common::configure().with_env("ACTIVITY_LOG_ENABLED", "false").create();

    app.scope(async || {
        assert!(activity().log("Ignored").await?.is_none());
        assert_eq!(Activity::query().count().await?, 0);

        Ok(())
    })
    .await
}

#[laravel::test]
async fn the_default_log_name_comes_from_the_config() -> laravel::Result<()> {
    let app = common::configure()
        .with_env("ACTIVITY_LOG_DEFAULT_LOG_NAME", "audit")
        .create();

    app.scope(async || {
        let activity = activity().log("Logged").await?.expect("an activity");

        assert_eq!(activity.log_name, "audit");

        Ok(())
    })
    .await
}
