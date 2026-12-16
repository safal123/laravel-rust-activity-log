mod common;

use common::Post;
use laravel::testing::prelude::*;
use laravel_rust_activity_log::{Activity, ActivityLogServiceProvider, LogOptions};

#[laravel::test(app = common::create)]
async fn the_migration_creates_the_activity_log_table(_app: Application) -> laravel::Result<()> {
    assert_eq!(Activity::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_clean_command_is_registered(app: Application) {
    app.command("list")
        .await
        .assert_successful()
        .assert_output_contains("activitylog:clean");
}

#[laravel::test]
async fn naming_a_column_the_model_does_not_have_stops_the_boot() {
    let error = common::configure_with(
        ActivityLogServiceProvider::new()
            .log_with::<Post>(LogOptions::new().only(["title", "headline"]).except(["summary"])),
    )
    .create()
    .boot()
    .await
    .expect_err("booting should fail")
    .to_string();

    assert!(error.contains("Post has no column `headline`"), "{error}");
    assert!(error.contains("Post has no column `summary`"), "{error}");
}

#[laravel::test]
async fn known_columns_boot_fine() {
    common::configure_with(
        ActivityLogServiceProvider::new().log_with::<Post>(LogOptions::new().only(["title"]).except(["body"])),
    )
    .create()
    .boot()
    .await
    .expect("booting should succeed");
}
