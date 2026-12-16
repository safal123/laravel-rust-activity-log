mod common;

use common::{Document, Post, User};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel_rust_activity_log::{Activity, activity, caused_by};

#[laravel::test(app = common::create)]
async fn for_subject_finds_a_records_activities_newest_first(_app: Application) -> laravel::Result<()> {
    let mut post = common::post("Hello").await?;
    common::post("Another post").await?;
    update!(post { title: "Changed" }).await?;

    let events: Vec<_> = Activity::for_subject(&post)
        .get()
        .await?
        .into_iter()
        .map(|a| a.event)
        .collect();

    assert_eq!(events, [Some("updated".to_owned()), Some("created".to_owned())]);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn for_subject_tells_models_with_the_same_key_apart(_app: Application) -> laravel::Result<()> {
    let post = common::post("Hello").await?;
    let user = common::user("Taylor").await?;
    activity().performed_on(&user).log("About the user").await?;

    // The post and the user may share a key, but they are different subjects.
    let descriptions: Vec<_> = Activity::for_subject(&post)
        .get()
        .await?
        .into_iter()
        .map(|a| a.description)
        .collect();

    assert_eq!(descriptions, ["created"]);
    assert_eq!(post.id, user.id, "both tables start counting at the same key");

    Ok(())
}

#[laravel::test(app = common::create)]
async fn caused_by_finds_what_a_user_did(_app: Application) -> laravel::Result<()> {
    let taylor = common::user("Taylor").await?;
    let abigail = common::user("Abigail").await?;

    caused_by(&taylor, activity().log("Taylor's")).await?;
    caused_by(&abigail, activity().log("Abigail's")).await?;

    let descriptions: Vec<_> = Activity::caused_by(&taylor)
        .get()
        .await?
        .into_iter()
        .map(|a| a.description)
        .collect();

    assert_eq!(descriptions, ["Taylor's"]);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn in_log_finds_a_logs_activities(_app: Application) -> laravel::Result<()> {
    activity().in_log("orders").log("First order").await?;
    activity().in_log("orders").log("Second order").await?;
    activity().log("Something else").await?;

    let descriptions: Vec<_> = Activity::in_log("orders")
        .get()
        .await?
        .into_iter()
        .map(|a| a.description)
        .collect();

    assert_eq!(descriptions, ["Second order", "First order"]);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_helpers_are_queries_you_can_narrow(_app: Application) -> laravel::Result<()> {
    let mut post = common::post("Hello").await?;
    update!(post { title: "Changed" }).await?;

    let created = Activity::for_subject(&post)
        .filter(Activity::event.eq("created"))
        .count()
        .await?;

    assert_eq!(created, 1);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn subject_loads_the_record(_app: Application) -> laravel::Result<()> {
    let post = common::post("Hello").await?;
    let activity = Activity::for_subject(&post).first().await?.expect("an activity");

    let subject = activity.subject(Post::query()).await?.expect("the post");

    assert_eq!(subject.id, post.id);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn subject_loads_records_with_uuid_keys(_app: Application) -> laravel::Result<()> {
    let document = create!(Document { name: "Report" }).await?;
    let activity = Activity::for_subject(&document).first().await?.expect("an activity");

    let subject = activity.subject(Document::query()).await?.expect("the document");

    assert_eq!(subject.id, document.id);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn subject_is_none_once_the_record_is_deleted(_app: Application) -> laravel::Result<()> {
    let post = common::post("Hello").await?;
    post.clone().delete().await?;
    let activity = Activity::for_subject(&post).first().await?.expect("an activity");

    assert!(activity.subject(Post::query()).await?.is_none());

    Ok(())
}

#[laravel::test(app = common::create)]
async fn subject_is_none_for_another_type_of_model(_app: Application) -> laravel::Result<()> {
    let post = common::post("Hello").await?;
    let activity = Activity::for_subject(&post).first().await?.expect("an activity");

    assert!(activity.subject(User::query()).await?.is_none());

    Ok(())
}

#[laravel::test(app = common::create)]
async fn subject_and_causer_are_none_when_not_recorded(_app: Application) -> laravel::Result<()> {
    let activity = activity().log("Nothing attached").await?.expect("an activity");

    assert!(activity.subject(Post::query()).await?.is_none());
    assert!(activity.causer(User::query()).await?.is_none());

    Ok(())
}

#[laravel::test(app = common::create)]
async fn causer_loads_the_user(_app: Application) -> laravel::Result<()> {
    let user = common::user("Taylor").await?;
    let activity = activity()
        .caused_by(&user)
        .log("Signed in")
        .await?
        .expect("an activity");

    let causer = activity.causer(User::query()).await?.expect("the user");

    assert_eq!(causer.id, user.id);

    Ok(())
}
