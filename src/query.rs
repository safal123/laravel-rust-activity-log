//! Reading the log from a model, and narrowing any activity query.

use laravel::db::Builder;
use laravel::model::Model;
use laravel::str::Uuid;

use crate::activity::Activity;
use crate::values::key_of;

/// Reads a model's activities from the model itself. Every model has it once the trait is in
/// scope:
///
/// ```ignore
/// use laravel_rust_activity_log::HasActivity;
///
/// let history = task.activities().get().await?;
/// let done_by_ada = ada.activities_as_causer().get().await?;
/// ```
pub trait HasActivity: Model + Sized {
    /// Activities about this record, newest first.
    fn activities(&self) -> Builder<Activity> {
        Activity::for_subject(self)
    }

    /// Activities this record caused, newest first.
    fn activities_as_causer(&self) -> Builder<Activity> {
        Activity::caused_by(self)
    }
}

impl<M: Model> HasActivity for M {}

/// Narrows a query of activities, so filters combine:
///
/// ```ignore
/// use laravel_rust_activity_log::{ActivityQuery, HasActivity};
///
/// let renames = task.activities().for_event("updated").caused_by(&ada).get().await?;
/// ```
pub trait ActivityQuery: Sized {
    /// Only activities about `subject`.
    fn for_subject<M: Model>(self, subject: &M) -> Self;

    /// Only activities `causer` caused.
    fn caused_by<M: Model>(self, causer: &M) -> Self;

    /// Only activities of one kind, such as `updated`.
    fn for_event(self, event: &str) -> Self;

    /// Only activities in the log named `log_name`.
    fn in_log(self, log_name: &str) -> Self;

    /// Only activities in any of the logs named `log_names`.
    fn in_logs<S: AsRef<str>>(self, log_names: &[S]) -> Self;

    /// Only activities logged in one [`batch`](crate::batch).
    fn in_batch(self, batch_uuid: Uuid) -> Self;
}

impl ActivityQuery for Builder<Activity> {
    fn for_subject<M: Model>(self, subject: &M) -> Self {
        self.filter(Activity::subject_type.eq(M::META.morph))
            .filter(Activity::subject_id.eq(key_of(subject)))
    }

    fn caused_by<M: Model>(self, causer: &M) -> Self {
        self.filter(Activity::causer_type.eq(M::META.morph))
            .filter(Activity::causer_id.eq(key_of(causer)))
    }

    fn for_event(self, event: &str) -> Self {
        self.filter(Activity::event.eq(event))
    }

    fn in_log(self, log_name: &str) -> Self {
        self.filter(Activity::log_name.eq(log_name))
    }

    fn in_logs<S: AsRef<str>>(self, log_names: &[S]) -> Self {
        let names: Vec<String> = log_names.iter().map(|name| name.as_ref().to_owned()).collect();

        self.filter(Activity::log_name.is_in(&names))
    }

    fn in_batch(self, batch_uuid: Uuid) -> Self {
        self.filter(Activity::batch_uuid.eq(batch_uuid))
    }
}
