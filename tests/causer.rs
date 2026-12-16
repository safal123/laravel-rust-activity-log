mod common;

use common::Post;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel_rust_activity_log::{Activity, ActivityLogServiceProvider};

async fn created_post(response: TestResponse) -> laravel::Result<Post> {
    response.assert_ok();
    let id: i64 = response.text().parse().expect("the new post's id");

    let post: Option<Post> = Post::find(id).await?;

    Ok(post.expect("the post"))
}

#[laravel::test(app = common::create)]
async fn a_logged_in_users_web_request_records_them_as_causer(app: Application) -> laravel::Result<()> {
    let user = common::user("Taylor").await?;

    let post = created_post(app.post("/posts").acting_as(&user).await).await?;

    let activity = Activity::for_subject(&post).first().await?.expect("an activity");

    assert_eq!(activity.causer_type.as_deref(), Some("user"));
    assert_eq!(activity.causer_id, Some(user.id.to_string()));
    assert_eq!(Activity::caused_by(&user).count().await?, 1);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_logged_in_users_api_request_records_them_as_causer(app: Application) -> laravel::Result<()> {
    let user = common::user("Taylor").await?;

    let post = created_post(app.post("/api/posts").acting_as(&user).await).await?;

    let activity = Activity::for_subject(&post).first().await?.expect("an activity");

    assert_eq!(activity.causer_id, Some(user.id.to_string()));

    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_guests_request_has_no_causer(app: Application) -> laravel::Result<()> {
    let post = created_post(app.post("/posts").await).await?;

    let activity = Activity::for_subject(&post).first().await?.expect("an activity");

    assert_eq!(activity.causer_type, None);
    assert_eq!(activity.causer_id, None);

    Ok(())
}

#[laravel::test]
async fn without_a_causer_type_requests_record_no_causer() -> laravel::Result<()> {
    let app = common::configure_with(ActivityLogServiceProvider::new().log::<Post>()).create();
    let user = app.scope(async || common::user("Taylor").await).await?;

    let response = app.post("/posts").acting_as(&user).await;

    app.scope(async || {
        let post = created_post(response).await?;
        let activity = Activity::for_subject(&post).first().await?.expect("an activity");

        assert_eq!(activity.causer_id, None);

        Ok(())
    })
    .await
}
