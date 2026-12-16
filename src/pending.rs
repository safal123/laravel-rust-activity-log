use laravel::model::{Model, create};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::activity::Activity;
use crate::config::ActivityLogConfig;
use crate::scope::{self, Causer};
use crate::values::key_of;

/// Starts an activity to log by hand. Finish it with [`PendingActivity::log`]:
///
/// ```no_run
/// # async fn example(order: impl laravel::model::Model) -> laravel::Result<()> {
/// laravel_rust_activity_log::activity()
///     .in_log("orders")
///     .performed_on(&order)
///     .event("exported")
///     .with_property("format", "csv")
///     .log("Exported the order")
///     .await?;
/// # Ok(()) }
/// ```
pub fn activity() -> PendingActivity {
    PendingActivity::default()
}

/// An activity being built by [`activity`]. Nothing is written until [`log`](Self::log).
#[derive(Debug, Default)]
#[must_use = "an activity is only written when you call `.log(..)`"]
pub struct PendingActivity {
    log_name: Option<String>,
    event: Option<String>,
    subject: Option<(String, String)>,
    causer: Option<Option<Causer>>,
    properties: Map<String, Value>,
}

impl PendingActivity {
    /// The log to write to, instead of the default one.
    pub fn in_log(mut self, log_name: impl Into<String>) -> Self {
        self.log_name = Some(log_name.into());
        self
    }

    /// The kind of activity, such as `exported`. Model activities use `created`, `updated` and
    /// `deleted`.
    pub fn event(mut self, event: impl Into<String>) -> Self {
        self.event = Some(event.into());
        self
    }

    /// The record the activity is about.
    pub fn performed_on<M: Model>(mut self, subject: &M) -> Self {
        self.subject = Some((M::META.morph.to_owned(), key_of(subject)));
        self
    }

    /// Who did it, instead of the logged-in user.
    pub fn caused_by<M: Model>(mut self, causer: &M) -> Self {
        self.causer = Some(Some(Causer::of(causer)));
        self
    }

    /// Records no causer, even when a user is logged in, for things the system did on its own.
    pub fn caused_by_nobody(mut self) -> Self {
        self.causer = Some(None);
        self
    }

    /// Stores `value` under `key` in the activity's properties.
    pub fn with_property(mut self, key: impl Into<String>, value: impl Serialize) -> Self {
        self.properties
            .insert(key.into(), serde_json::to_value(value).unwrap_or(Value::Null));
        self
    }

    /// Stores every field of `properties`, which must serialize to a JSON object, in the
    /// activity's properties. Anything else is stored under the key `value`.
    pub fn with_properties(mut self, properties: impl Serialize) -> Self {
        match serde_json::to_value(properties).unwrap_or(Value::Null) {
            Value::Object(fields) => self.properties.extend(fields),
            Value::Null => {}
            value => {
                self.properties.insert("value".to_owned(), value);
            }
        }
        self
    }

    /// Writes the activity with `description`. Returns `None` without writing anything when the
    /// activity log is turned off or paused with [`without_logging`](crate::without_logging).
    pub async fn log(self, description: impl Into<String>) -> laravel::Result<Option<Activity>> {
        let config = laravel::config();
        let config = config.section::<ActivityLogConfig>();

        if !config.enabled || scope::is_paused() {
            return Ok(None);
        }

        let log_name = self.log_name.unwrap_or_else(|| config.default_log_name.clone());
        let causer = self.causer.unwrap_or_else(scope::current_causer);
        let (subject_type, subject_id) = self.subject.unzip();
        let (causer_type, causer_id) = causer.map(|causer| (causer.causer_type, causer.causer_id)).unzip();

        let activity = create!(Activity {
            log_name,
            description: description.into(),
            event: self.event,
            subject_type,
            subject_id,
            causer_type,
            causer_id,
            properties: Value::Object(self.properties),
            batch_uuid: scope::current_batch(),
        })
        .await?;

        Ok(Some(activity))
    }
}
