# Changelog

All notable changes to `laravel-rust-activity-log` are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate uses [Semantic Versioning](https://semver.org/).

## [0.1.1] - Unreleased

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
