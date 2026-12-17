# Changelog

All notable changes to `laravel-rust-activity-log` are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate uses [Semantic Versioning](https://semver.org/).

## [0.2.0] - Unreleased

Closer to spatie/laravel-activitylog: readable entries, easier queries, more options, and hooks.

### Added

- `LogOptions::describe(|event, model| ..)` writes a model's descriptions.
- Placeholders in any description: `:subject.<column>`, `:causer.<column>`, and `:properties.<key>`. Hidden columns are never filled in.
- `Activity::changes()` lists what changed, column by column.
- `HasActivity`: `model.activities()` and `model.activities_as_causer()` on every model.
- `ActivityQuery`: `for_subject`, `caused_by`, `for_event`, `in_log`, `in_logs`, and `in_batch` filters that combine on any activity query. `Activity::for_event` and `Activity::in_logs` start one.
- `LogOptions::log_all_columns`, `log_empty_changes`, and `skip_if_only_changed`.
- Hooks: `LogOptions::tap`, `activity().tap`, and `ActivityLogServiceProvider::before_logging`, all given an `ActivityDraft`.
- `activity().with_changes(attributes, old)` and `activity().created_at(timestamp)`.
- Soft deletes: setting `deleted_at` logs `deleted`, and clearing it logs `restored`. `ModelEvent::Restored` is new.
- `activitylog:clean --force`.

### Changed

- **Breaking:** in production, `activitylog:clean` asks before deleting, and does nothing without `--force` when no one can answer, such as in a scheduled run. Add `--force` to a scheduled clean.
- **Breaking:** `LogOptions` is now `LogOptions<M>`, typed by its model, so `describe` and `tap` can see the model. Code that passes `LogOptions::new()` straight to `log_with` doesn't change.
- **Breaking:** a soft delete was logged as `updated`; it is now `deleted`. `ModelEvent` is `#[non_exhaustive]`.

## [0.1.1] - 2026-12-17

### Added

- Support for laravel-rust 0.2: turn on the `laravel-rust-0-2` feature for a migration written the way 0.2 expects. Apps on 0.3 and 0.4 change nothing.

## [0.1.0] - 2026-12-17

### Added

- Logs the creates, updates, and deletes of the models you choose, with the new and old values of the changed columns. Each entry is written in the same transaction as its change.
- `LogOptions` to pick a model's log, the columns it logs (`only`, `except`), and which writes are logged (`events`). Unknown column names stop the app from starting.
- `password` and `remember_token` are never logged, and `ACTIVITY_LOG_HIDDEN` hides more columns.
- `activity()` to log your own activities, with a subject, causer, event, and properties.
- The logged-in user is recorded as the causer of what each request logs. `caused_by` names one for commands and jobs.
- `batch` to group activities, and `without_logging` to pause the log.
- Query helpers on `Activity`: `for_subject`, `caused_by`, `in_log`, `in_batch`, and `subject` and `causer` to load the records back.
- The `activitylog:clean` command deletes activities older than `ACTIVITY_LOG_KEEP_DAYS`.
