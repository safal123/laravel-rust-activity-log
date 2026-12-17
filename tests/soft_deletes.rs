//! Soft deletes: setting `deleted_at` logs `deleted`, and clearing it logs `restored`.

mod common;

use common::Note;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel_rust_activity_log::{ActivityLogServiceProvider, ActivityQuery, HasActivity, LogOptions, ModelEvent};

fn logging_notes() -> Application {
    common::configure_with(ActivityLogServiceProvider::new().log::<Note>()).create()
}

fn logging_note_restores_only() -> Application {
    common::configure_with(
        ActivityLogServiceProvider::new().log_with(
            LogOptions::<Note>::new()
                .events([ModelEvent::Restored])
                .describe(|event, note| format!("{} was {event}", note.title)),
        ),
    )
    .create()
}

async fn events(note: &Note) -> laravel::Result<Vec<String>> {
    Ok(note
        .activities()
        .get()
        .await?
        .into_iter()
        .rev()
        .filter_map(|activity| activity.event)
        .collect())
}

fn now() -> Timestamp {
    laravel::now().into()
}

#[laravel::test(app = logging_notes)]
async fn soft_deleting_and_restoring_are_logged(_app: Application) -> laravel::Result<()> {
    let mut note = common::note("Draft").await?;

    update!(note {
        deleted_at: Some(now())
    })
    .await?;
    update!(note {
        deleted_at: None::<Timestamp>
    })
    .await?;
    update!(note { title: "Final" }).await?;

    assert_eq!(events(&note).await?, ["created", "deleted", "restored", "updated"]);

    let restored = note
        .activities()
        .for_event("restored")
        .first()
        .await?
        .expect("an activity");
    assert_eq!(restored.changes()[0].column, "deleted_at");
    assert_eq!(restored.changes()[0].new, Some(serde_json::Value::Null));

    Ok(())
}

#[laravel::test(app = logging_note_restores_only)]
async fn the_events_option_picks_soft_delete_events_too(_app: Application) -> laravel::Result<()> {
    let mut note = common::note("Draft").await?;

    update!(note {
        deleted_at: Some(now())
    })
    .await?;
    update!(note { title: "Renamed" }).await?;
    update!(note {
        deleted_at: None::<Timestamp>
    })
    .await?;

    let activities = note.activities().get().await?;

    assert_eq!(activities.len(), 1);
    assert_eq!(activities[0].event.as_deref(), Some("restored"));
    assert_eq!(activities[0].description, "Renamed was restored");

    Ok(())
}
