# Activity Log for Laravel for Rust

[![CI](https://github.com/safal123/laravel-rust-activity-log/actions/workflows/ci.yml/badge.svg)](https://github.com/safal123/laravel-rust-activity-log/actions/workflows/ci.yml)

Keep a history of what happens in your [Laravel for Rust](https://laravel.com/rust) application: who created, changed, or deleted which record, with the old and new values, plus anything else you choose to log.

```rust
for activity in todo.activities().get().await? {
    println!("{}", activity.description);
    for change in activity.changes() {
        println!("  {}: {:?} → {:?}", change.column, change.old, change.new);
    }
}
// Todo "Buy oat milk" was updated by Taylor
//   title: Some("Buy milk") → Some("Buy oat milk")
// Todo "Buy milk" was created by Taylor
//   title: None → Some("Buy milk")
```

It follows [spatie/laravel-activitylog](https://spatie.be/docs/laravel-activitylog) closely, so if you know that package, you know this one. See [Coming from spatie/laravel-activitylog](#coming-from-spatielaravel-activitylog).

It works with laravel-rust 0.2, 0.3, and 0.4, and is tested on PostgreSQL and SQLite.

## Installing

Add the crate:

```shell
cargo add laravel-rust-activity-log
```

Register its service provider in `src/app.rs`. Pick the models to log, and the user type to record as the one who made each change:

```rust
use laravel_rust_activity_log::ActivityLogServiceProvider;

use crate::models::{Todo, User};

Application::configure()
    .with_providers(|providers| {
        providers.add(
            ActivityLogServiceProvider::new()
                .log::<Todo>()
                .causer::<User>(),
        );
    })
```

On laravel-rust **0.2**, turn on the crate's `laravel-rust-0-2` feature. Version 0.2 writes migrations differently, and the feature gives you the matching migration (without it, the build fails with "`migrate` ... must take `&mut AnyTransaction<'_>`"):

```toml
laravel-rust-activity-log = { version = "0.2", features = ["laravel-rust-0-2"] }
```

Then create its table:

```shell
laravel migrate
```

That's it. Every create, update, and delete of a `Todo` is now logged, along with who did it.

## What gets logged

| Write | Event | Stored values |
| --- | --- | --- |
| Creating a record | `created` | `attributes`: every column |
| Updating a record | `updated` | `attributes`: the new values, and `old`: the previous values, of the changed columns only |
| Deleting a record | `deleted` | `old`: every column, so you can see what was deleted |
| Soft deleting a record (setting `deleted_at`) | `deleted` | `attributes` and `old` of the changed columns, as for an update |
| Restoring a soft-deleted record (clearing `deleted_at`) | `restored` | `attributes` and `old` of the changed columns, as for an update |

A few things keep the log useful:

- **Secrets are never logged.** `password` and `remember_token` are always left out. Add more columns for every model with `ACTIVITY_LOG_HIDDEN`, or for one model with `except` (below).
- **Updates that change nothing aren't logged.** Saving a record without changing a logged column, or changing only `updated_at`, writes no entry. `updated_at` itself is never stored in an update, since every update changes it.
- **An entry is saved together with its change.** It is written right when the change is, inside the same transaction, so if the transaction rolls back, the entry goes with it. If writing the entry fails, the write returns that error, and inside a transaction the change rolls back too.
- **Any key type works.** Integer, UUID, ULID, and string keys are all stored as text.

### Choosing what to log for a model

Use `log_with` and `LogOptions` instead of `log`:

```rust
use laravel_rust_activity_log::{ActivityLogServiceProvider, LogOptions, ModelEvent};

ActivityLogServiceProvider::new()
    .log_with::<Post>(
        LogOptions::new()
            .in_log("posts")                       // a separate log for posts
            .only(["title", "status"])             // log only these columns
            .except(["internal_notes"])            // never log these columns
            .events([ModelEvent::Created, ModelEvent::Deleted]), // skip updates and restores
    )
```

| Option | What it does |
| --- | --- |
| `in_log("posts")` | Writes this model's activities to their own log. |
| `only([..])` | Logs only these columns. An update that changes none of them isn't logged. |
| `except([..])` | Never logs these columns. |
| `events([..])` | Logs only these of `Created`, `Updated`, `Deleted`, and `Restored`. |
| `skip_if_only_changed([..])` | Skips an update when only these columns changed, such as a `views` counter. Changed along with something else, they're logged. |
| `log_all_columns()` | Stores every logged column in an update, not only the changed ones, so each entry holds the whole record. |
| `log_empty_changes()` | Logs an update even when no logged column changed. |
| `describe(..)` | Writes each entry's description ([below](#readable-descriptions)). |
| `tap(..)` | Changes each entry before it's saved, with the model at hand ([below](#changing-activities-before-theyre-saved)). |

If you name a column the model doesn't have, the app refuses to start and tells you which one, so a typo can't quietly stop a column from being hidden.

### Readable descriptions

By default, a model activity's description is its event: `created`, `updated`, `deleted`, or `restored`. Write your own with `describe`, which gets the event and the model:

```rust
LogOptions::new().describe(|event, todo: &Todo| format!("Todo \"{}\" was {event} by :causer.name", todo.title))
// Todo "Buy milk" was updated by Taylor
```

Any description, including your own activities', may use placeholders, filled in when the entry is saved:

| Placeholder | Filled in with |
| --- | --- |
| `:subject.<column>` | A column of the record the activity is about, such as `:subject.title` |
| `:causer.<column>` | A column of who did it, such as `:causer.name` |
| `:properties.<key>` | One of the activity's properties, such as `:properties.count`. Use dots for nested values: `:properties.order.total`. |

A placeholder with no value, such as `:causer.name` when no one is logged in, is left as written. Hidden columns, such as `:causer.password`, are never filled in.

### What isn't logged

Activities come from model events, so writes that skip model events aren't logged:

- bulk writes on a query, such as `Post::query().filter(..).update_values(..)`, `.delete()` on a query, `insert`, and `upsert`
- writes made with `.quietly()` or `delete_quietly()`, or inside `model::without_events`

Encrypted columns are logged as their encrypted text. Leave them out with `except`.

## Reading the log

Every model can read its own history once `HasActivity` is in scope:

```rust
use laravel_rust_activity_log::HasActivity;

todo.activities().get().await?;                    // everything that happened to this todo
user.activities_as_causer().paginate(20).await?;   // everything this user did
```

`Activity` is a model, and each helper returns a query, newest first, that you can narrow, sort, or paginate further:

```rust
use laravel_rust_activity_log::Activity;

Activity::for_subject(&todo).get().await?;            // same as todo.activities()
Activity::caused_by(&user).get().await?;              // same as user.activities_as_causer()
Activity::in_log("orders").get().await?;              // one log
Activity::in_logs(&["orders", "invoices"]).get().await?; // several logs
Activity::for_event("updated").get().await?;          // one kind of activity
Activity::in_batch(uuid).get().await?;                // one batch, oldest first (below)
```

With `ActivityQuery` in scope, the same filters combine on any activity query:

```rust
use laravel_rust_activity_log::{ActivityQuery, HasActivity};

let renames_by_ada = todo.activities().for_event("updated").caused_by(&ada).get().await?;
```

Each `Activity` has:

| Field or method | What it holds |
| --- | --- |
| `description`, `event`, `log_name`, `created_at` | What happened, and when |
| `changes()` | What changed, one `AttributeChange { column, old, new }` per column. `old` is `None` for a created record and `new` is `None` for a deleted one. |
| `attributes()`, `old()` | The new and previous column values, for model activities |
| `property::<T>("key")` | One of the properties you stored, read as a `T` |
| `subject(Todo::query())` | Loads the record the activity is about, or `None` if it's been deleted |
| `causer(User::query())` | Loads who did it, or `None` |

For example, a todo's history page:

```rust
pub async fn show(todo: Todo) -> laravel::Result<Page> {
    let activities = todo.activities().limit(20).get().await?;

    Ok(inertia::render("Todos/Show", props! { todo, activities }))
}
```

## Logging your own activities

For things that aren't a model write, such as an export or a sign-in, log an activity yourself:

```rust
use laravel_rust_activity_log::activity;

activity()
    .performed_on(&order)          // what it was about (optional)
    .event("exported")             // a short name for the kind of activity (optional)
    .in_log("orders")              // which log (optional, defaults to "default")
    .with_property("format", "csv") // any extra data (optional)
    .log("Exported the order")
    .await?;
```

The logged-in user is the causer. Use `.caused_by(&user)` to name someone else, or `.caused_by_nobody()` for something the system did on its own. The description may use [placeholders](#readable-descriptions), such as `:subject.number`.

| Method | What it does |
| --- | --- |
| `with_properties(value)` | Stores every field of a struct or JSON object at once. |
| `with_changes(attributes, old)` | Records a change the way model activities do, so `changes()` can read it. Pass `()` for an empty side. |
| `created_at(timestamp)` | Backdates the entry, such as for an import of older history. |
| `tap(\|draft\| ..)` | Changes the entry just before it's saved. |

`log` returns the saved `Activity`, or `None` when the activity log is turned off.

## Who did it

With `.causer::<User>()`, the provider adds a middleware to the `web` and `api` groups that records the logged-in user as the causer of everything the request logs. Guests' changes are logged without a causer.

Console commands and queue jobs have no logged-in user. Name one for a block of code with `caused_by`:

```rust
use laravel_rust_activity_log::caused_by;

caused_by(&admin, async {
    // everything logged in here was caused by `admin`
})
.await;
```

## Changing activities before they're saved

Three hooks can change an entry before it's saved. Each gets an `ActivityDraft`, whose fields (`description`, `log_name`, `event`, `properties`, and the rest) you may change:

```rust
ActivityLogServiceProvider::new()
    // for one model, with the model at hand
    .log_with::<Todo>(LogOptions::new().tap(|draft, todo| draft.set_property("list", todo.list_id)))
    // for every activity
    .before_logging(|draft| draft.set_property("app_version", env!("CARGO_PKG_VERSION")))

// for one activity
activity().tap(|draft| draft.log_name = "imports".into()).log("Imported").await?;
```

They run in that order: the model's `tap`, the activity's own `tap`, then the `before_logging` hooks in the order you added them. Placeholders are filled in after all of them, so hooks may use them too.

## Grouping activities

Wrap work in `batch` to give every activity it logs the same `batch_uuid`, such as all the changes one checkout makes:

```rust
use laravel_rust_activity_log::batch;

batch(async {
    // create the order, update the stock, log the payment...
})
.await;
```

A batch inside another batch joins the outer one. Find a batch's activities with `Activity::in_batch(uuid)`.

## Pausing the log

Seeders and imports often shouldn't fill the log. Run them inside `without_logging`:

```rust
use laravel_rust_activity_log::without_logging;

without_logging(async {
    // nothing in here is logged
})
.await;
```

## Cleaning up old activities

The log grows forever unless you prune it. `activitylog:clean` deletes activities older than `ACTIVITY_LOG_KEEP_DAYS` (365 by default):

```shell
laravel activitylog:clean              # older than ACTIVITY_LOG_KEEP_DAYS
laravel activitylog:clean --days 30    # older than 30 days
laravel activitylog:clean --log orders # only the orders log
```

In production (`APP_ENV=production`), it asks before deleting anything, and does nothing when no one can answer, such as in a scheduled run. Pass `--force` to clean without asking. To run it every day, add it to your schedule in `src/console/mod.rs`:

```rust
#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("activitylog:clean --force").daily();
}
```

## Configuration

Set these in your `.env`. All of them are optional.

| Variable | Default | What it does |
| --- | --- | --- |
| `ACTIVITY_LOG_ENABLED` | `true` | Set to `false` to stop logging. Nothing is written while it's off. |
| `ACTIVITY_LOG_DEFAULT_LOG_NAME` | `default` | The log activities go into when no other log is named. |
| `ACTIVITY_LOG_HIDDEN` | (none) | More columns never to log, for every model, separated by commas. `password` and `remember_token` are always hidden. |
| `ACTIVITY_LOG_KEEP_DAYS` | `365` | How many days `activitylog:clean` keeps. |

## The table

The migration creates `activity_log`:

| Column | Holds |
| --- | --- |
| `id` | The activity's ID |
| `log_name` | Which log it belongs to |
| `description` | What happened, in words |
| `event` | `created`, `updated`, `deleted`, `restored`, or your own event name |
| `subject_type`, `subject_id` | The record it's about, such as `todo` and `42` |
| `causer_type`, `causer_id` | Who did it, such as `user` and `7` |
| `properties` | JSON: `attributes`, `old`, and your own properties |
| `batch_uuid` | The batch it was logged in |
| `created_at` | When it happened |

## Coming from spatie/laravel-activitylog

| spatie/laravel-activitylog | This crate |
| --- | --- |
| `use LogsActivity` + `getActivitylogOptions()` | `.log_with::<Model>(LogOptions::new()..)` on the provider |
| `logOnly`, `logExcept`, `default_except_attributes` | `only`, `except`, `ACTIVITY_LOG_HIDDEN` |
| `logOnlyDirty()` | The default. `log_all_columns()` turns it off. |
| `dontLogEmptyChanges()` / `logEmptyChanges()` | The default / `log_empty_changes()` |
| `dontLogIfAttributesChangedOnly([..])` | `skip_if_only_changed([..])` |
| `$recordEvents` | `events([..])` |
| `useLogName` | `in_log` |
| `setDescriptionForEvent` | `describe(\|event, model\| ..)` |
| `:subject.x`, `:causer.x`, `:properties.x` placeholders | The same |
| `beforeActivityLogged`, `tap`, `Activity::beforeLogging` | `LogOptions::tap`, `activity().tap`, `before_logging` |
| `activity()->performedOn()->causedBy()->withProperties()->log()` | `activity().performed_on().caused_by().with_properties().log()` |
| `causedByAnonymous`, `withChanges`, `createdAt`, `event` | `caused_by_nobody`, `with_changes`, `created_at`, `event` |
| `Activity::defaultCauser($user, fn)` | `caused_by(&user, async { .. })` |
| `withoutLogging(fn)`, `ACTIVITYLOG_ENABLED` | `without_logging(async { .. })`, `ACTIVITY_LOG_ENABLED` |
| `$model->activities`, `activitiesAsCauser` | `model.activities()`, `activities_as_causer()` |
| `forSubject`, `causedBy`, `inLog`, `forEvent` | The same, in snake case |
| `attribute_changes` | `attributes()`, `old()`, and `changes()` |
| A `batch_uuid` column you add yourself | Built in: `batch(async { .. })` and `in_batch` |
| `activitylog:clean {log} --days --force` | `activitylog:clean --log --days --force` |

Not carried over: logging related models' columns (`user.name` in `logOnly`), pivot models, buffering entries until after the response (entries are saved in the write's transaction instead), and a custom activity model or table.

## License

MIT. See [LICENSE](LICENSE).
