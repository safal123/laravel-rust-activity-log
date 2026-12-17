//! The activity about to be saved, which hooks may change.

use std::sync::Arc;

use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::{Map, Value};

/// An activity about to be saved. Hooks receive it and may change any field: add a property,
/// rewrite the description, or move it to another log.
///
/// Placeholders such as `:subject.title` in the description are filled in after every hook has
/// run, so hooks may use them too.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ActivityDraft {
    pub log_name: String,
    pub description: String,
    pub event: Option<String>,
    pub subject_type: Option<String>,
    pub subject_id: Option<String>,
    pub causer_type: Option<String>,
    pub causer_id: Option<String>,
    pub properties: Map<String, Value>,
    pub batch_uuid: Option<Uuid>,
    /// When it happened. `None` means now.
    pub created_at: Option<Timestamp>,
}

impl ActivityDraft {
    /// Stores `value` under `key` in the properties.
    pub fn set_property(&mut self, key: impl Into<String>, value: impl serde::Serialize) {
        self.properties
            .insert(key.into(), serde_json::to_value(value).unwrap_or(Value::Null));
    }
}

pub(crate) type Hook = Arc<dyn Fn(&mut ActivityDraft) + Send + Sync>;

/// The hooks registered with
/// [`ActivityLogServiceProvider::before_logging`](crate::ActivityLogServiceProvider::before_logging),
/// kept in the container.
#[derive(Clone, Default)]
pub(crate) struct Hooks(pub Vec<Hook>);

impl Hooks {
    /// The app's hooks, or none when the provider isn't registered.
    pub(crate) async fn current() -> Arc<Self> {
        laravel::resolve::<Self>().await.map(Into::into).unwrap_or_default()
    }

    pub(crate) fn run(&self, draft: &mut ActivityDraft) {
        for hook in &self.0 {
            hook(draft);
        }
    }
}
