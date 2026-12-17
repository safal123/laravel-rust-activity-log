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
    // A user with the same key as the post. Counters don't restart between tests on every
    // database, so the key is given rather than hoped for.
    let user = create!(User {
        id: post.id,
        name: "Taylor",
        email: "taylor@example.com",
        password: "password",
    })
    .await?;
    activity().performed_on(&user).log("About the user").await?;

    // The post and the user share a key, but they are different subjects.
    let descriptions: Vec<_> = Activity::for_subject(&post)
        .get()
        .await?
        .into_iter()
        .map(|a| a.description)
        .collect();

    assert_eq!(descriptions, ["created"]);
    assert_eq!(post.id, user.id);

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

#[laravel::test(app = common::create)]
async fn a_model_reads_its_own_activities(_app: Application) -> laravel::Result<()> {
    use laravel_rust_activity_log::HasActivity;

    let ada = common::user("Ada").await?;
    let mut post = caused_by(&ada, common::post("Hello")).await?;
    update!(post { title: "Changed" }).await?;

    assert_eq!(post.activities().count().await?, 2);
    assert_eq!(ada.activities_as_causer().count().await?, 1);
    assert_eq!(ada.activities().count().await?, 0);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn for_event_finds_one_kind_of_activity(_app: Application) -> laravel::Result<()> {
    let mut post = common::post("Hello").await?;
    update!(post { title: "Changed" }).await?;
    activity().event("exported").log("Exported").await?;

    let updated = Activity::for_event("updated").get().await?;

    assert_eq!(updated.len(), 1);
    assert_eq!(updated[0].subject_id, Some(post.id.to_string()));
    assert_eq!(Activity::for_event("exported").count().await?, 1);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn in_logs_finds_activities_in_any_of_several_logs(_app: Application) -> laravel::Result<()> {
    activity().in_log("orders").log("Order").await?;
    activity().in_log("invoices").log("Invoice").await?;
    activity().in_log("emails").log("Email").await?;

    let descriptions: Vec<String> = Activity::in_logs(&["orders", "invoices"])
        .get()
        .await?
        .into_iter()
        .map(|a| a.description)
        .collect();

    assert_eq!(descriptions, ["Invoice", "Order"]);
    assert_eq!(Activity::in_logs::<&str>(&[]).count().await?, 0);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn activity_filters_combine(_app: Application) -> laravel::Result<()> {
    use laravel_rust_activity_log::{ActivityQuery, HasActivity, batch};

    let ada = common::user("Ada").await?;
    let grace = common::user("Grace").await?;
    let mut post = common::post("Hello").await?;

    caused_by(&ada, async { update!(post { title: "By Ada" }).await }).await?;
    caused_by(&grace, async { update!(post { title: "By Grace" }).await }).await?;
    let in_batch = batch(async {
        activity()
            .performed_on(&post)
            .in_log("audits")
            .event("checked")
            .log("Checked")
            .await
    })
    .await?
    .expect("an activity");

    let by_ada = post.activities().for_event("updated").caused_by(&ada).get().await?;
    assert_eq!(by_ada.len(), 1);
    assert_eq!(by_ada[0].attributes().expect("attributes")["title"], "By Ada");

    let posts_updates = Activity::query()
        .for_subject(&post)
        .for_event("updated")
        .count()
        .await?;
    assert_eq!(posts_updates, 2);

    assert_eq!(Activity::query().in_log("audits").count().await?, 1);
    assert_eq!(Activity::query().in_logs(&["audits", "default"]).count().await?, 4);
    let batch_uuid = in_batch.batch_uuid.expect("a batch");
    assert_eq!(Activity::query().in_batch(batch_uuid).count().await?, 1);

    Ok(())
}
