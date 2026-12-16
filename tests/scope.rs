mod common;

use laravel::testing::prelude::*;
use laravel_rust_activity_log::{Activity, activity, batch, caused_by, without_logging};

#[laravel::test(app = common::create)]
async fn caused_by_sets_the_causer_for_the_work_it_runs(_app: Application) -> laravel::Result<()> {
    let user = common::user("Taylor").await?;

    let post = caused_by(&user, common::post("Hello")).await?;

    let activity = Activity::for_subject(&post).first().await?.expect("an activity");

    assert_eq!(activity.causer_type.as_deref(), Some("user"));
    assert_eq!(activity.causer_id, Some(user.id.to_string()));

    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_previous_causer_comes_back_after_caused_by(_app: Application) -> laravel::Result<()> {
    let taylor = common::user("Taylor").await?;
    let abigail = common::user("Abigail").await?;

    caused_by(&taylor, async {
        caused_by(&abigail, activity().log("Inner")).await?;

        let outer = activity().log("Outer").await?.expect("an activity");

        assert_eq!(outer.causer_id, Some(taylor.id.to_string()));

        Ok::<_, laravel::Error>(())
    })
    .await?;

    let after = activity().log("After").await?.expect("an activity");

    assert_eq!(after.causer_id, None);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_batch_groups_its_activities(_app: Application) -> laravel::Result<()> {
    batch(async {
        activity().log("First").await?;
        activity().log("Second").await?;

        Ok::<_, laravel::Error>(())
    })
    .await?;

    let outside = activity().log("Outside").await?.expect("an activity");
    let uuid = Activity::query()
        .filter(Activity::description.eq("First"))
        .first()
        .await?
        .and_then(|activity| activity.batch_uuid)
        .expect("a batch");

    let descriptions: Vec<_> = Activity::in_batch(uuid)
        .get()
        .await?
        .into_iter()
        .map(|activity| activity.description)
        .collect();

    assert_eq!(descriptions, ["First", "Second"]);
    assert_eq!(outside.batch_uuid, None);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_batch_inside_a_batch_joins_the_outer_one(_app: Application) -> laravel::Result<()> {
    let (outer, inner) = batch(async {
        let outer = activity().log("Outer").await?.expect("an activity");
        let inner = batch(activity().log("Inner")).await?.expect("an activity");

        Ok::<_, laravel::Error>((outer, inner))
    })
    .await?;

    assert!(outer.batch_uuid.is_some());
    assert_eq!(outer.batch_uuid, inner.batch_uuid);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn each_batch_gets_its_own_uuid(_app: Application) -> laravel::Result<()> {
    let first = batch(activity().log("First")).await?.expect("an activity");
    let second = batch(activity().log("Second")).await?.expect("an activity");

    assert_ne!(first.batch_uuid, second.batch_uuid);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn model_writes_are_not_logged_without_logging(_app: Application) -> laravel::Result<()> {
    let post = without_logging(common::post("Imported")).await?;

    assert_eq!(Activity::for_subject(&post).count().await?, 0);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn without_logging_ends_even_when_its_work_fails(_app: Application) -> laravel::Result<()> {
    let failed: laravel::Result<()> = without_logging(async { Err(laravel::Error::msg("import failed")) }).await;

    assert!(failed.is_err());
    assert!(activity().log("Still logging").await?.is_some());

    Ok(())
}
