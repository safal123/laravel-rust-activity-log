//! Logging a model's creates, updates, deletes, and restores from its model events.

use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use laravel::container::Registrar;
use laravel::event::Event;
use laravel::model::{Created, Deleted, Model, Updated};
use serde_json::{Map, Value};

use crate::config::hidden_columns;
use crate::draft::ActivityDraft;
use crate::pending::activity;
use crate::scope;
use crate::values::{attributes, to_json};

/// The column a soft-deleting model sets when it is deleted and clears when it is restored.
const SOFT_DELETE_COLUMN: &str = "deleted_at";

type Describe<M> = Arc<dyn Fn(ModelEvent, &M) -> String + Send + Sync>;
type Tap<M> = Arc<dyn Fn(&mut ActivityDraft, &M) + Send + Sync>;

/// How a model's activities are logged. Pass it to
/// [`ActivityLogServiceProvider::log_with`](crate::ActivityLogServiceProvider::log_with).
pub struct LogOptions<M> {
    log_name: Option<String>,
    only: Option<Vec<String>>,
    except: Vec<String>,
    events: Option<Vec<ModelEvent>>,
    all_columns: bool,
    empty_changes: bool,
    ignored_changes: Vec<String>,
    describe: Option<Describe<M>>,
    tap: Option<Tap<M>>,
    model: PhantomData<fn(&M)>,
}

/// A model write that can be logged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ModelEvent {
    Created,
    Updated,
    /// A delete, or a soft delete: an update that sets `deleted_at`.
    Deleted,
    /// An update that clears `deleted_at`, undoing a soft delete.
    Restored,
}

impl ModelEvent {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Updated => "updated",
            Self::Deleted => "deleted",
            Self::Restored => "restored",
        }
    }
}

impl fmt::Display for ModelEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl<M> Default for LogOptions<M> {
    fn default() -> Self {
        Self {
            log_name: None,
            only: None,
            except: Vec::new(),
            events: None,
            all_columns: false,
            empty_changes: false,
            ignored_changes: Vec::new(),
            describe: None,
            tap: None,
            model: PhantomData,
        }
    }
}

impl<M> Clone for LogOptions<M> {
    fn clone(&self) -> Self {
        Self {
            log_name: self.log_name.clone(),
            only: self.only.clone(),
            except: self.except.clone(),
            events: self.events.clone(),
            all_columns: self.all_columns,
            empty_changes: self.empty_changes,
            ignored_changes: self.ignored_changes.clone(),
            describe: self.describe.clone(),
            tap: self.tap.clone(),
            model: PhantomData,
        }
    }
}

impl<M> fmt::Debug for LogOptions<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LogOptions")
            .field("log_name", &self.log_name)
            .field("only", &self.only)
            .field("except", &self.except)
            .field("events", &self.events)
            .field("all_columns", &self.all_columns)
            .field("empty_changes", &self.empty_changes)
            .field("ignored_changes", &self.ignored_changes)
            .field("describe", &self.describe.is_some())
            .field("tap", &self.tap.is_some())
            .finish()
    }
}

impl<M> LogOptions<M> {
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

    /// Log only these writes, instead of all of them.
    pub fn events(mut self, events: impl IntoIterator<Item = ModelEvent>) -> Self {
        self.events = Some(events.into_iter().collect());
        self
    }

    /// On an update, store every logged column, not only the changed ones, so each entry holds
    /// the whole record. [`Activity::changes`](crate::Activity::changes) still lists only what
    /// changed.
    pub fn log_all_columns(mut self) -> Self {
        self.all_columns = true;
        self
    }

    /// Log an update even when none of the logged columns changed, such as a save that only
    /// touched `updated_at`.
    pub fn log_empty_changes(mut self) -> Self {
        self.empty_changes = true;
        self
    }

    /// Don't log an update when only these columns changed, such as a view counter or a
    /// `last_seen_at`. An update that changes them along with another column is logged with
    /// all of its changes.
    pub fn skip_if_only_changed<S: Into<String>>(mut self, columns: impl IntoIterator<Item = S>) -> Self {
        self.ignored_changes.extend(columns.into_iter().map(Into::into));
        self
    }

    /// Writes each activity's description, instead of the event's name. It may use
    /// placeholders such as `:causer.name`:
    ///
    /// ```ignore
    /// LogOptions::new().describe(|event, task: &Task| format!("Task \"{}\" was {event} by :causer.name", task.title))
    /// ```
    pub fn describe(mut self, describe: impl Fn(ModelEvent, &M) -> String + Send + Sync + 'static) -> Self {
        self.describe = Some(Arc::new(describe));
        self
    }

    /// Changes each activity just before it is saved, with the model at hand, such as to add a
    /// property. The app's [`before_logging`](crate::ActivityLogServiceProvider::before_logging)
    /// hooks run after it.
    pub fn tap(mut self, tap: impl Fn(&mut ActivityDraft, &M) + Send + Sync + 'static) -> Self {
        self.tap = Some(Arc::new(tap));
        self
    }

    fn logs(&self, event: ModelEvent) -> bool {
        self.events.as_ref().is_none_or(|events| events.contains(&event))
    }

    /// The column names these options mention that `M` doesn't have.
    pub(crate) fn unknown_columns(&self) -> Vec<String>
    where
        M: Model,
    {
        self.only
            .iter()
            .flatten()
            .chain(&self.except)
            .chain(&self.ignored_changes)
            .filter(|column| !M::META.columns.iter().any(|field| field.name == column.as_str()))
            .cloned()
            .collect()
    }

    /// Whether `column` is logged under these options and the app's hidden columns.
    fn is_logged(&self, hidden: &[String], column: &str) -> bool {
        let listed = |columns: &[String]| columns.iter().any(|name| name == column);

        self.only.as_deref().is_none_or(listed) && !listed(&self.except) && !listed(hidden)
    }
}

/// Listens for `M`'s model events and logs them with `options`.
///
/// The listeners run when the write happens, inside its transaction, so an activity is saved
/// or rolled back together with the change it records.
pub(crate) fn listen<M: Model + Send + Sync + 'static>(app: &mut Registrar, options: LogOptions<M>) {
    let options = Arc::new(options);
    let events = app.events();

    if options.logs(ModelEvent::Created) {
        let options = options.clone();
        events.listen_at_dispatch(move |event: Event<Created<M>>| {
            let options = options.clone();
            async move { log_created(&options, &event.model).await }
        });
    }

    // Soft deletes and restores are updates too.
    if [ModelEvent::Updated, ModelEvent::Deleted, ModelEvent::Restored]
        .into_iter()
        .any(|event| options.logs(event))
    {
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

async fn log_created<M: Model>(options: &LogOptions<M>, model: &M) -> laravel::Result<()> {
    let hidden = hidden_columns();
    let attributes = attributes(model, |column| options.is_logged(&hidden, column));

    write(options, model, ModelEvent::Created, Some(attributes), None).await
}

async fn log_updated<M: Model>(options: &LogOptions<M>, event: &Updated<M>) -> laravel::Result<()> {
    let hidden = hidden_columns();
    let updated_at = M::META.updated_at.as_ref().map(|stamp| stamp.name);
    let kind = kind_of_update(event);

    if !options.logs(kind) {
        return Ok(());
    }

    let mut new = Map::new();
    let mut old = Map::new();

    for change in &event.changes {
        if Some(change.column) == updated_at || !options.is_logged(&hidden, change.column) {
            continue;
        }

        new.insert(change.column.to_owned(), to_json(&change.new));
        old.insert(change.column.to_owned(), to_json(&change.old));
    }

    if kind == ModelEvent::Updated {
        let only_ignored = !new.is_empty() && new.keys().all(|column| options.ignored_changes.contains(column));

        // Saving a model without changing anything it logs, or only touching `updated_at`, isn't
        // worth an entry unless the app asks for one.
        if only_ignored || (new.is_empty() && !options.empty_changes) {
            return Ok(());
        }
    }

    if options.all_columns {
        let all = attributes(&event.model, |column| {
            Some(column) != updated_at && options.is_logged(&hidden, column)
        });
        for (column, value) in all {
            old.entry(column.clone()).or_insert_with(|| value.clone());
            new.entry(column).or_insert(value);
        }
    }

    write(options, &event.model, kind, Some(new), Some(old)).await
}

/// Whether an update is a soft delete, a restore, or a plain update.
fn kind_of_update<M>(event: &Updated<M>) -> ModelEvent {
    let soft_delete = event
        .changes
        .iter()
        .find(|change| change.column == SOFT_DELETE_COLUMN)
        .map(|change| (to_json(&change.old).is_null(), to_json(&change.new).is_null()));

    match soft_delete {
        Some((true, false)) => ModelEvent::Deleted,
        Some((false, true)) => ModelEvent::Restored,
        _ => ModelEvent::Updated,
    }
}

async fn log_deleted<M: Model>(options: &LogOptions<M>, model: &M) -> laravel::Result<()> {
    let hidden = hidden_columns();
    let old = attributes(model, |column| options.is_logged(&hidden, column));

    write(options, model, ModelEvent::Deleted, None, Some(old)).await
}

async fn write<M: Model>(
    options: &LogOptions<M>,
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

    let description = match &options.describe {
        Some(describe) => describe(event, model),
        None => event.as_str().to_owned(),
    };

    pending
        .save(description, |draft| {
            if let Some(tap) = &options.tap {
                tap(draft, model);
            }
        })
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    type Options = LogOptions<()>;

    fn hidden() -> Vec<String> {
        vec!["password".to_owned()]
    }

    #[test]
    fn every_column_but_the_hidden_ones_is_logged_by_default() {
        let options = Options::new();

        assert!(options.is_logged(&hidden(), "title"));
        assert!(!options.is_logged(&hidden(), "password"));
    }

    #[test]
    fn only_limits_the_logged_columns() {
        let options = Options::new().only(["title"]);

        assert!(options.is_logged(&hidden(), "title"));
        assert!(!options.is_logged(&hidden(), "body"));
    }

    #[test]
    fn except_wins_over_only() {
        let options = Options::new().only(["title", "body"]).except(["body"]);

        assert!(options.is_logged(&hidden(), "title"));
        assert!(!options.is_logged(&hidden(), "body"));
    }

    #[test]
    fn hidden_columns_stay_hidden_even_when_listed_in_only() {
        let options = Options::new().only(["password"]);

        assert!(!options.is_logged(&hidden(), "password"));
    }

    #[test]
    fn all_events_are_logged_unless_some_are_chosen() {
        assert!(Options::new().logs(ModelEvent::Deleted));
        assert!(Options::new().logs(ModelEvent::Restored));

        let options = Options::new().events([ModelEvent::Created]);

        assert!(options.logs(ModelEvent::Created));
        assert!(!options.logs(ModelEvent::Deleted));
    }

    #[test]
    fn events_display_as_their_names() {
        assert_eq!(ModelEvent::Restored.to_string(), "restored");
        assert_eq!(format!("was {}", ModelEvent::Updated), "was updated");
    }
}
