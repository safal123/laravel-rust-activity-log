//! Readable entries: descriptions written per model, placeholders, and the changes accessor.

mod common;

use common::{Post, User};
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel_rust_activity_log::{AttributeChange, HasActivity, LogOptions, activity, caused_by};
use serde_json::json;

fn describing_posts() -> Application {
    common::create_logging_posts_with(
        LogOptions::new().describe(|event, post: &Post| format!("Post \"{}\" was {event} by :causer.name", post.title)),
    )
}

async fn created_post(response: TestResponse) -> laravel::Result<Post> {
    let id: i64 = response.assert_ok().text().parse().expect("a post id");

    Ok(Post::find(id).await?.expect("the post"))
}

#[laravel::test(app = describing_posts)]
async fn a_model_description_is_written_from_the_event_and_the_model(_app: Application) -> laravel::Result<()> {
    let ada = common::user("Ada").await?;
    let mut post = caused_by(&ada, common::post("Hello")).await?;
    caused_by(&ada, async { update!(post { title: "Goodbye" }).await }).await?;

    let descriptions: Vec<String> = post
        .activities()
        .get()
        .await?
        .into_iter()
        .map(|a| a.description)
        .collect();

    assert_eq!(
        descriptions,
        [
            "Post \"Goodbye\" was updated by Ada",
            "Post \"Hello\" was created by Ada"
        ]
    );

    Ok(())
}

#[laravel::test(app = describing_posts)]
async fn the_logged_in_user_fills_in_causer_placeholders(app: Application) -> laravel::Result<()> {
    let grace = common::user("Grace").await?;

    let post = created_post(app.post("/posts").acting_as(&grace).await).await?;
    let activity = post.activities().first().await?.expect("an activity");

    assert_eq!(activity.description, "Post \"From the web\" was created by Grace");

    Ok(())
}

#[laravel::test(app = describing_posts)]
async fn a_causer_placeholder_without_a_causer_is_left_as_written(_app: Application) -> laravel::Result<()> {
    let post = common::post("Lonely").await?;
    let activity = post.activities().first().await?.expect("an activity");

    assert_eq!(activity.description, "Post \"Lonely\" was created by :causer.name");

    Ok(())
}

#[laravel::test(app = common::create)]
async fn manual_descriptions_fill_in_subject_causer_and_property_placeholders(
    _app: Application,
) -> laravel::Result<()> {
    let ada = common::user("Ada").await?;
    let post = common::post("Hello").await?;

    let activity = activity()
        .performed_on(&post)
        .caused_by(&ada)
        .with_property("format", "csv")
        .log(":causer.name exported :subject.title as :properties.format.")
        .await?
        .expect("an activity");

    assert_eq!(activity.description, "Ada exported Hello as csv.");

    Ok(())
}

#[laravel::test(app = common::create)]
async fn hidden_columns_are_never_filled_in(_app: Application) -> laravel::Result<()> {
    let ada = common::user("Ada").await?;

    let activity = activity()
        .caused_by(&ada)
        .log("Secret: :causer.password, token: :causer.remember_token")
        .await?
        .expect("an activity");

    assert_eq!(
        activity.description,
        "Secret: :causer.password, token: :causer.remember_token"
    );

    Ok(())
}

#[laravel::test(app = common::create)]
async fn changes_lists_what_an_update_changed(_app: Application) -> laravel::Result<()> {
    let mut post = common::post("Hello").await?;
    update!(post {
        title: "Goodbye",
        views: 3
    })
    .await?;

    let activity = post.activities().first().await?.expect("an activity");

    assert_eq!(
        activity.changes(),
        [
            AttributeChange {
                column: "title".into(),
                old: Some(json!("Hello")),
                new: Some(json!("Goodbye"))
            },
            AttributeChange {
                column: "views".into(),
                old: Some(json!(0)),
                new: Some(json!(3))
            },
        ]
    );

    Ok(())
}

#[laravel::test(app = common::create)]
async fn changes_of_a_create_have_no_old_values(_app: Application) -> laravel::Result<()> {
    let post = create!(Post { title: "Hello" }).await?;

    let activity = post.activities().first().await?.expect("an activity");
    let title = activity.changes().into_iter().find(|change| change.column == "title");

    assert_eq!(
        title,
        Some(AttributeChange {
            column: "title".into(),
            old: None,
            new: Some(json!("Hello"))
        })
    );

    Ok(())
}

#[laravel::test(app = common::create)]
async fn any_model_can_read_its_activities_even_if_not_logged(_app: Application) -> laravel::Result<()> {
    // `HasActivity` works for any model, including one the app doesn't log.
    let ada: User = common::user("Ada").await?;

    assert_eq!(ada.activities().count().await?, 0);

    Ok(())
}
