use laravel::model::{Model, create};
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::activity::Activity;
use crate::config::{ActivityLogConfig, hidden_columns};
use crate::draft::{ActivityDraft, Hooks};
use crate::placeholders::{self, Sources};
use crate::scope::{self, Causer};
use crate::values::attributes;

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
#[derive(Default)]
#[must_use = "an activity is only written when you call `.log(..)`"]
pub struct PendingActivity {
    log_name: Option<String>,
    event: Option<String>,
    subject: Option<Party>,
    causer: Option<Option<Party>>,
    properties: Map<String, Value>,
    created_at: Option<Timestamp>,
    taps: Vec<OwnTap>,
}

/// A change an activity makes to itself with [`PendingActivity::tap`].
type OwnTap = Box<dyn FnOnce(&mut ActivityDraft) + Send>;

/// A subject or causer: who it is, and its columns for placeholders.
struct Party {
    who: Causer,
    columns: Option<Map<String, Value>>,
}

impl Party {
    fn of<M: Model>(model: &M) -> Self {
        Self {
            who: Causer::of(model),
            columns: Some(attributes(model, |_| true)),
        }
    }
}

impl std::fmt::Debug for PendingActivity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingActivity")
            .field("log_name", &self.log_name)
            .field("event", &self.event)
            .field("subject", &self.subject.as_ref().map(|party| &party.who))
            .field(
                "causer",
                &self
                    .causer
                    .as_ref()
                    .map(|causer| causer.as_ref().map(|party| &party.who)),
            )
            .field("properties", &self.properties)
            .field("created_at", &self.created_at)
            .field("taps", &self.taps.len())
            .finish()
    }
}

impl PendingActivity {
    /// The log to write to, instead of the default one.
    pub fn in_log(mut self, log_name: impl Into<String>) -> Self {
        self.log_name = Some(log_name.into());
        self
    }

    /// The kind of activity, such as `exported`. Model activities use `created`, `updated`,
    /// `deleted`, and `restored`.
    pub fn event(mut self, event: impl Into<String>) -> Self {
        self.event = Some(event.into());
        self
    }

    /// The record the activity is about. Its columns can be used in the description as
    /// `:subject.<column>`.
    pub fn performed_on<M: Model>(mut self, subject: &M) -> Self {
        self.subject = Some(Party::of(subject));
        self
    }

    /// Who did it, instead of the logged-in user. Its columns can be used in the description as
    /// `:causer.<column>`.
    pub fn caused_by<M: Model>(mut self, causer: &M) -> Self {
        self.causer = Some(Some(Party::of(causer)));
        self
    }

    /// Records no causer, even when a user is logged in, for things the system did on its own.
    pub fn caused_by_nobody(mut self) -> Self {
        self.causer = Some(None);
        self
    }

    /// Stores `value` under `key` in the activity's properties. It can be used in the
    /// description as `:properties.<key>`.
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

    /// Records a change the way model activities do, so [`Activity::changes`] can read it:
    /// `attributes` holds the new values and `old` the previous ones. Pass `()` for a side
    /// with nothing in it, such as `old` for something new.
    pub fn with_changes(self, attributes: impl Serialize, old: impl Serialize) -> Self {
        self.with_optional("attributes", attributes).with_optional("old", old)
    }

    fn with_optional(mut self, key: &str, value: impl Serialize) -> Self {
        match serde_json::to_value(value).unwrap_or(Value::Null) {
            Value::Null => {
                self.properties.remove(key);
            }
            value => {
                self.properties.insert(key.to_owned(), value);
            }
        }
        self
    }

    /// When it happened, instead of now, such as for an import of older history.
    pub fn created_at(mut self, at: impl Into<Timestamp>) -> Self {
        self.created_at = Some(at.into());
        self
    }

    /// Changes the activity just before it is saved, after everything else has been set.
    pub fn tap(mut self, tap: impl FnOnce(&mut ActivityDraft) + Send + 'static) -> Self {
        self.taps.push(Box::new(tap));
        self
    }

    /// Writes the activity with `description`. Returns `None` without writing anything when the
    /// activity log is turned off or paused with [`without_logging`](crate::without_logging).
    ///
    /// Placeholders in the description, such as `:subject.title`, `:causer.name`, and
    /// `:properties.count`, are filled in with their values.
    pub async fn log(self, description: impl Into<String>) -> laravel::Result<Option<Activity>> {
        self.save(description.into(), |_| {}).await
    }

    /// Writes the activity, letting `model_tap` change it before the activity's own taps and
    /// the app's hooks run.
    pub(crate) async fn save(
        self,
        description: String,
        model_tap: impl FnOnce(&mut ActivityDraft),
    ) -> laravel::Result<Option<Activity>> {
        let config = laravel::config();
        let config = config.section::<ActivityLogConfig>();

        if !config.enabled || scope::is_paused() {
            return Ok(None);
        }

        let causer = match self.causer {
            Some(causer) => causer,
            None => scope::current_causer().map(|who| Party {
                columns: scope::causer_columns(&who),
                who,
            }),
        };
        let (subject_type, subject_id) = self
            .subject
            .as_ref()
            .map(|party| (party.who.causer_type.clone(), party.who.causer_id.clone()))
            .unzip();
        let (causer_type, causer_id) = causer
            .as_ref()
            .map(|party| (party.who.causer_type.clone(), party.who.causer_id.clone()))
            .unzip();

        let mut draft = ActivityDraft {
            log_name: self.log_name.unwrap_or_else(|| config.default_log_name.clone()),
            description,
            event: self.event,
            subject_type,
            subject_id,
            causer_type,
            causer_id,
            properties: self.properties,
            batch_uuid: scope::current_batch(),
            created_at: self.created_at,
        };

        model_tap(&mut draft);
        for tap in self.taps {
            tap(&mut draft);
        }
        Hooks::current().await.run(&mut draft);

        let hidden = hidden_columns();
        let visible = |party: Option<&Party>| {
            party.and_then(|party| party.columns.clone()).map(|mut columns| {
                columns.retain(|column, _| !hidden.contains(column));
                columns
            })
        };
        let subject = visible(self.subject.as_ref());
        let causer = visible(causer.as_ref());

        let description = placeholders::replace(
            &draft.description,
            &Sources {
                subject: subject.as_ref(),
                causer: causer.as_ref(),
                properties: &draft.properties,
            },
        );

        let activity = create!(Activity {
            log_name: draft.log_name,
            description,
            event: draft.event,
            subject_type: draft.subject_type,
            subject_id: draft.subject_id,
            causer_type: draft.causer_type,
            causer_id: draft.causer_id,
            properties: Value::Object(draft.properties),
            batch_uuid: draft.batch_uuid,
            created_at: draft.created_at.unwrap_or_else(|| laravel::now().into()),
        })
        .await?;

        Ok(Some(activity))
    }
}
