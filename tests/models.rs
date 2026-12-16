mod common;

use common::{Document, Post};
use laravel::db;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel_rust_activity_log::{Activity, LogOptions, ModelEvent};
use serde_json::json;

#[laravel::test(app = common::create)]
async fn creating_a_model_logs_its_columns(_app: Application) -> laravel::Result<()> {
    let post = create!(Post {
        title: "Hello",
        body: Some("World")
    })
    .await?;

    let activity = Activity::for_subject(&post).first().await?.expect("an activity");

    assert_eq!(activity.event.as_deref(), Some("created"));
    assert_eq!(activity.description, "created");
    assert_eq!(activity.log_name, "default");
    assert_eq!(activity.subject_type.as_deref(), Some("post"));
    assert_eq!(activity.subject_id, Some(post.id.to_string()));

    let attributes = activity.attributes().expect("attributes");
    assert_eq!(attributes["title"], json!("Hello"));
    assert_eq!(attributes["body"], json!("World"));
    assert_eq!(attributes["views"], json!(0));
    assert!(activity.old().is_none());

    Ok(())
}

#[laravel::test(app = common::create)]
async fn updating_a_model_logs_only_what_changed(_app: Application) -> laravel::Result<()> {
    let mut post = common::post("Hello").await?;

    update!(post { title: "Goodbye" }).await?;

    let activity = Activity::for_subject(&post).first().await?.expect("an activity");

    assert_eq!(activity.event.as_deref(), Some("updated"));
    assert_eq!(activity.attributes(), json!({ "title": "Goodbye" }).as_object());
    assert_eq!(activity.old(), json!({ "title": "Hello" }).as_object());

    Ok(())
}

#[laravel::test(app = common::create)]
async fn an_update_that_changes_nothing_is_not_logged(_app: Application) -> laravel::Result<()> {
    let mut post = common::post("Hello").await?;

    update!(post { title: "Hello" }).await?;

    assert_eq!(Activity::for_subject(&post).count().await?, 1);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_change_to_updated_at_alone_is_not_logged(_app: Application) -> laravel::Result<()> {
    let mut post = common::post("Hello").await?;

    update!(post {
        updated_at: laravel::now()
    })
    .await?;

    assert_eq!(Activity::for_subject(&post).count().await?, 1);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn deleting_a_model_logs_its_last_values(_app: Application) -> laravel::Result<()> {
    let post = common::post("Hello").await?;

    post.clone().delete().await?;

    let activity = Activity::for_subject(&post).first().await?.expect("an activity");

    assert_eq!(activity.event.as_deref(), Some("deleted"));
    assert_eq!(activity.old().expect("old values")["title"], json!("Hello"));
    assert!(activity.attributes().is_none());

    Ok(())
}

#[laravel::test(app = common::create)]
async fn models_with_uuid_keys_are_logged_by_their_key(_app: Application) -> laravel::Result<()> {
    let document = create!(Document { name: "Report" }).await?;

    let activity = Activity::for_subject(&document).first().await?.expect("an activity");

    assert_eq!(activity.subject_type.as_deref(), Some("document"));
    assert_eq!(activity.subject_id, Some(document.id.to_string()));

    Ok(())
}

#[laravel::test(app = common::create)]
async fn quiet_writes_are_not_logged(_app: Application) -> laravel::Result<()> {
    let post = create!(Post { title: "Hello" }).quietly().await?;

    assert_eq!(Activity::for_subject(&post).count().await?, 0);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn bulk_query_writes_are_not_logged(_app: Application) -> laravel::Result<()> {
    let post = common::post("Hello").await?;

    Post::query()
        .filter(Post::id.eq(post.id))
        .update_values(db::values! { "title": "Bulk" })
        .await?;

    assert_eq!(Activity::for_subject(&post).count().await?, 1);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_rolled_back_change_leaves_no_activity(_app: Application) -> laravel::Result<()> {
    let result = db::transaction(async |_| {
        common::post("Never saved").await?;

        Err::<(), _>(laravel::Error::msg("roll it back"))
    })
    .await;

    assert!(result.is_err());
    assert_eq!(Activity::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_committed_change_keeps_its_activity(_app: Application) -> laravel::Result<()> {
    let post = db::transaction(async |_| common::post("Saved").await).await?;

    assert_eq!(Activity::for_subject(&post).count().await?, 1);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn unlogged_models_are_not_logged(_app: Application) -> laravel::Result<()> {
    common::user("Taylor").await?;

    assert_eq!(Activity::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn only_logs_the_chosen_columns() -> laravel::Result<()> {
    let app = common::configure_with(
        laravel_rust_activity_log::ActivityLogServiceProvider::new()
            .log_with::<Post>(LogOptions::new().only(["title"])),
    )
    .create();

    app.scope(async || {
        let mut post = create!(Post {
            title: "Hello",
            body: Some("Body")
        })
        .await?;
        update!(post { body: Some("Changed") }).await?;

        let activities = Activity::for_subject(&post).get().await?;

        assert_eq!(activities.len(), 1, "a change to an unlogged column isn't logged");
        assert_eq!(activities[0].attributes(), json!({ "title": "Hello" }).as_object());

        Ok(())
    })
    .await
}

#[laravel::test]
async fn except_leaves_columns_out() -> laravel::Result<()> {
    let app = common::configure_with(
        laravel_rust_activity_log::ActivityLogServiceProvider::new().log_with::<Post>(LogOptions::new().except([
            "body",
            "created_at",
            "updated_at",
        ])),
    )
    .create();

    app.scope(async || {
        let post = create!(Post {
            title: "Hello",
            body: Some("Body")
        })
        .await?;

        let activity = Activity::for_subject(&post).first().await?.expect("an activity");
        let attributes = activity.attributes().expect("attributes");

        assert!(attributes.contains_key("title"));
        assert!(!attributes.contains_key("body"));
        assert!(!attributes.contains_key("created_at"));

        Ok(())
    })
    .await
}

#[laravel::test]
async fn events_limits_which_writes_are_logged() -> laravel::Result<()> {
    let app = common::configure_with(
        laravel_rust_activity_log::ActivityLogServiceProvider::new()
            .log_with::<Post>(LogOptions::new().events([ModelEvent::Deleted])),
    )
    .create();

    app.scope(async || {
        let mut post = common::post("Hello").await?;
        update!(post { title: "Changed" }).await?;
        post.clone().delete().await?;

        let events: Vec<_> = Activity::for_subject(&post)
            .get()
            .await?
            .into_iter()
            .map(|a| a.event)
            .collect();

        assert_eq!(events, [Some("deleted".to_owned())]);

        Ok(())
    })
    .await
}

#[laravel::test]
async fn in_log_names_the_models_log() -> laravel::Result<()> {
    let app = common::configure_with(
        laravel_rust_activity_log::ActivityLogServiceProvider::new()
            .log_with::<Post>(LogOptions::new().in_log("posts")),
    )
    .create();

    app.scope(async || {
        let post = common::post("Hello").await?;

        let activity = Activity::for_subject(&post).first().await?.expect("an activity");

        assert_eq!(activity.log_name, "posts");

        Ok(())
    })
    .await
}

#[laravel::test]
async fn passwords_and_remember_tokens_are_never_logged() -> laravel::Result<()> {
    let app = common::configure_with(
        laravel_rust_activity_log::ActivityLogServiceProvider::new().log_with::<common::User>(LogOptions::new()),
    )
    .create();

    app.scope(async || {
        let user = common::user("Taylor").await?;

        let activity = Activity::for_subject(&user).first().await?.expect("an activity");
        let attributes = activity.attributes().expect("attributes");

        assert!(attributes.contains_key("email"));
        assert!(!attributes.contains_key("password"));
        assert!(!attributes.contains_key("remember_token"));

        Ok(())
    })
    .await
}

#[laravel::test]
async fn activity_log_hidden_hides_more_columns_for_every_model() -> laravel::Result<()> {
    let app = common::configure()
        .with_env("ACTIVITY_LOG_HIDDEN", "body,views")
        .create();

    app.scope(async || {
        let post = create!(Post {
            title: "Hello",
            body: Some("Secret")
        })
        .await?;

        let activity = Activity::for_subject(&post).first().await?.expect("an activity");
        let attributes = activity.attributes().expect("attributes");

        assert!(attributes.contains_key("title"));
        assert!(!attributes.contains_key("body"));
        assert!(!attributes.contains_key("views"));

        Ok(())
    })
    .await
}

#[laravel::test]
async fn nothing_is_logged_when_the_activity_log_is_off() -> laravel::Result<()> {
    let app = common::configure().with_env("ACTIVITY_LOG_ENABLED", "false").create();

    app.scope(async || {
        let mut post = common::post("Hello").await?;
        update!(post { title: "Changed" }).await?;
        post.delete().await?;

        assert_eq!(Activity::query().count().await?, 0);

        Ok(())
    })
    .await
}
