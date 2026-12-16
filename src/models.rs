//! Logging a model's creates, updates, and deletes from its model events.

use laravel::container::Registrar;
use laravel::event::Event;
use laravel::model::{Created, Deleted, Model, Updated};
use serde_json::{Map, Value};

use crate::config::ActivityLogConfig;
use crate::pending::activity;
use crate::scope;
use crate::values::{attributes, to_json};

/// How a model's activities are logged. Pass it to
/// [`ActivityLogServiceProvider::log_with`](crate::ActivityLogServiceProvider::log_with).
#[derive(Clone, Debug, Default)]
pub struct LogOptions {
    log_name: Option<String>,
    only: Option<Vec<String>>,
    except: Vec<String>,
    events: Option<Vec<ModelEvent>>,
}

/// A model write that can be logged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelEvent {
    Created,
    Updated,
    Deleted,
}

impl ModelEvent {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Updated => "updated",
            Self::Deleted => "deleted",
        }
    }
}

impl LogOptions {
    pub fn new() -> Self {
        Self::default()
    }

    /// The log to write this model's activities to, instead of the default one.
    pub fn in_log(mut self, log_name: impl Into<String>) -> Self {
        self.log_name = Some(log_name.into());
        self
    }

    /// Log only these columns. An update that changes none of them isn't logged.
    pub fn only<S: Into<String>>(mut self, columns: impl IntoIterator<Item = S>) -> Self {
        self.only = Some(columns.into_iter().map(Into::into).collect());
        self
    }

    /// Never log these columns, in addition to `ACTIVITY_LOG_HIDDEN`.
    pub fn except<S: Into<String>>(mut self, columns: impl IntoIterator<Item = S>) -> Self {
        self.except.extend(columns.into_iter().map(Into::into));
        self
    }

    /// Log only these writes, instead of all three.
    pub fn events(mut self, events: impl IntoIterator<Item = ModelEvent>) -> Self {
        self.events = Some(events.into_iter().collect());
        self
    }

    fn logs(&self, event: ModelEvent) -> bool {
        self.events.as_ref().is_none_or(|events| events.contains(&event))
    }

    /// The column names these options mention that `M` doesn't have.
    pub(crate) fn unknown_columns<M: Model>(&self) -> Vec<String> {
        self.only
            .iter()
            .flatten()
            .chain(&self.except)
            .filter(|column| !M::META.columns.iter().any(|field| field.name == column.as_str()))
            .cloned()
            .collect()
    }
}

/// Whether `column` of `M` is logged under `options` and the app's hidden columns.
fn is_logged(options: &LogOptions, hidden: &[String], column: &str) -> bool {
    let listed = |columns: &[String]| columns.iter().any(|name| name == column);

    options.only.as_deref().is_none_or(listed) && !listed(&options.except) && !listed(hidden)
}

/// Listens for `M`'s model events and logs them with `options`.
///
/// The listeners run when the write happens, inside its transaction, so an activity is saved
/// or rolled back together with the change it records.
pub(crate) fn listen<M: Model + Send + Sync + 'static>(app: &mut Registrar, options: LogOptions) {
    let events = app.events();

    if options.logs(ModelEvent::Created) {
        let options = options.clone();
        events.listen_at_dispatch(move |event: Event<Created<M>>| {
            let options = options.clone();
            async move { log_created(&options, &event.model).await }
        });
    }

    if options.logs(ModelEvent::Updated) {
        let options = options.clone();
        events.listen_at_dispatch(move |event: Event<Updated<M>>| {
            let options = options.clone();
            async move { log_updated(&options, &event).await }
        });
    }

    if options.logs(ModelEvent::Deleted) {
        events.listen_at_dispatch(move |event: Event<Deleted<M>>| {
            let options = options.clone();
            async move { log_deleted(&options, &event.model).await }
        });
    }
}

async fn log_created<M: Model>(options: &LogOptions, model: &M) -> laravel::Result<()> {
    let hidden = hidden();
    let attributes = attributes(model, |column| is_logged(options, &hidden, column));

    write(options, model, ModelEvent::Created, Some(attributes), None).await
}

async fn log_updated<M: Model>(options: &LogOptions, event: &Updated<M>) -> laravel::Result<()> {
    let hidden = hidden();
    let updated_at = M::META.updated_at.as_ref().map(|stamp| stamp.name);
    let mut new = Map::new();
    let mut old = Map::new();

    for change in &event.changes {
        if Some(change.column) == updated_at || !is_logged(options, &hidden, change.column) {
            continue;
        }

        new.insert(change.column.to_owned(), to_json(&change.new));
        old.insert(change.column.to_owned(), to_json(&change.old));
    }

    // Saving a model without changing anything it logs, or only touching `updated_at`, isn't
    // worth an entry.
    if new.is_empty() {
        return Ok(());
    }

    write(options, &event.model, ModelEvent::Updated, Some(new), Some(old)).await
}

async fn log_deleted<M: Model>(options: &LogOptions, model: &M) -> laravel::Result<()> {
    let hidden = hidden();
    let old = attributes(model, |column| is_logged(options, &hidden, column));

    write(options, model, ModelEvent::Deleted, None, Some(old)).await
}

async fn write<M: Model>(
    options: &LogOptions,
    model: &M,
    event: ModelEvent,
    new: Option<Map<String, Value>>,
    old: Option<Map<String, Value>>,
) -> laravel::Result<()> {
    if scope::is_paused() {
        return Ok(());
    }

    let mut pending = activity().performed_on(model).event(event.as_str());

    if let Some(log_name) = &options.log_name {
        pending = pending.in_log(log_name);
    }
    if let Some(new) = new {
        pending = pending.with_property("attributes", new);
    }
    if let Some(old) = old {
        pending = pending.with_property("old", old);
    }

    pending.log(event.as_str()).await?;

    Ok(())
}

/// Columns no model logs: secrets every app has, and the app's `ACTIVITY_LOG_HIDDEN`.
const ALWAYS_HIDDEN: [&str; 2] = ["password", "remember_token"];

fn hidden() -> Vec<String> {
    let config = laravel::config();
    let extra = &config.section::<ActivityLogConfig>().hidden;

    ALWAYS_HIDDEN
        .iter()
        .map(|&column| column.to_owned())
        .chain(extra.iter().cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hidden() -> Vec<String> {
        vec!["password".to_owned()]
    }

    #[test]
    fn every_column_but_the_hidden_ones_is_logged_by_default() {
        let options = LogOptions::new();

        assert!(is_logged(&options, &hidden(), "title"));
        assert!(!is_logged(&options, &hidden(), "password"));
    }

    #[test]
    fn only_limits_the_logged_columns() {
        let options = LogOptions::new().only(["title"]);

        assert!(is_logged(&options, &hidden(), "title"));
        assert!(!is_logged(&options, &hidden(), "body"));
    }

    #[test]
    fn except_wins_over_only() {
        let options = LogOptions::new().only(["title", "body"]).except(["body"]);

        assert!(is_logged(&options, &hidden(), "title"));
        assert!(!is_logged(&options, &hidden(), "body"));
    }

    #[test]
    fn hidden_columns_stay_hidden_even_when_listed_in_only() {
        let options = LogOptions::new().only(["password"]);

        assert!(!is_logged(&options, &hidden(), "password"));
    }

    #[test]
    fn all_events_are_logged_unless_some_are_chosen() {
        assert!(LogOptions::new().logs(ModelEvent::Deleted));

        let options = LogOptions::new().events([ModelEvent::Created]);

        assert!(options.logs(ModelEvent::Created));
        assert!(!options.logs(ModelEvent::Deleted));
    }
}
