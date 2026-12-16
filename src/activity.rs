use laravel::db::Builder;
use laravel::model::{Model, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::values::key_of;

/// One entry in the activity log.
///
/// The subject is the record the activity is about and the causer is who did it. Both are
/// stored as a morph type (such as `todo`) and the record's key as text, so any model can be
/// either, whatever its key type.
#[model(table = "activity_log")]
pub struct Activity {
    pub id: i64,
    pub log_name: String,
    pub description: String,
    pub event: Option<String>,
    pub subject_type: Option<String>,
    pub subject_id: Option<String>,
    pub causer_type: Option<String>,
    pub causer_id: Option<String>,
    pub properties: Value,
    pub batch_uuid: Option<Uuid>,
    pub created_at: Timestamp,
}

impl Activity {
    /// Activities about `subject`, newest first.
    pub fn for_subject<M: Model>(subject: &M) -> Builder<Self> {
        Self::query()
            .filter(Self::subject_type.eq(M::META.morph))
            .filter(Self::subject_id.eq(key_of(subject)))
            .order_by(Self::id.desc())
    }

    /// Activities that `causer` caused, newest first.
    pub fn caused_by<M: Model>(causer: &M) -> Builder<Self> {
        Self::query()
            .filter(Self::causer_type.eq(M::META.morph))
            .filter(Self::causer_id.eq(key_of(causer)))
            .order_by(Self::id.desc())
    }

    /// Activities in the log named `log_name`, newest first.
    pub fn in_log(log_name: &str) -> Builder<Self> {
        Self::query()
            .filter(Self::log_name.eq(log_name))
            .order_by(Self::id.desc())
    }

    /// Activities logged together in one [`batch`](crate::batch), in the order they happened.
    pub fn in_batch(batch_uuid: Uuid) -> Builder<Self> {
        Self::query()
            .filter(Self::batch_uuid.eq(batch_uuid))
            .order_by(Self::id.asc())
    }

    /// The new values of a model's columns: every logged column for `created`, and the changed
    /// ones for `updated`.
    pub fn attributes(&self) -> Option<&Map<String, Value>> {
        self.properties.get("attributes")?.as_object()
    }

    /// The previous values of a model's columns: the changed ones for `updated`, and every
    /// logged column for `deleted`.
    pub fn old(&self) -> Option<&Map<String, Value>> {
        self.properties.get("old")?.as_object()
    }

    /// The property stored under `key`, read as a `T`. `None` when it is missing or isn't a `T`.
    pub fn property<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        serde_json::from_value(self.properties.get(key)?.clone()).ok()
    }

    /// Loads the subject with `query`, such as `activity.subject(Todo::query())`. `None` when
    /// the activity has no subject, the subject is another type of model, or it has since been
    /// deleted (or `query` filters it out).
    pub async fn subject<M: Model>(&self, query: Builder<M>) -> laravel::Result<Option<M>> {
        find(query, self.subject_type.as_deref(), self.subject_id.as_deref()).await
    }

    /// Loads the causer with `query`, such as `activity.causer(User::query())`. `None` when no
    /// one caused the activity, the causer is another type of model, or it has since been
    /// deleted (or `query` filters it out).
    pub async fn causer<M: Model>(&self, query: Builder<M>) -> laravel::Result<Option<M>> {
        find(query, self.causer_type.as_deref(), self.causer_id.as_deref()).await
    }
}

async fn find<M: Model>(query: Builder<M>, morph: Option<&str>, id: Option<&str>) -> laravel::Result<Option<M>> {
    let (Some(morph), Some(id)) = (morph, id) else {
        return Ok(None);
    };

    if morph != M::META.morph {
        return Ok(None);
    }

    let Some(key) = parse_key::<M::Key>(id) else {
        return Ok(None);
    };

    query.find(key).await
}

/// Reads a key stored as text back into its type: numbers as numbers, and everything else, such
/// as UUIDs and strings, as a JSON string.
fn parse_key<K: DeserializeOwned>(id: &str) -> Option<K> {
    serde_json::from_str(id)
        .ok()
        .or_else(|| serde_json::from_value(Value::String(id.to_owned())).ok())
}

#[cfg(test)]
mod tests {
    use super::parse_key;

    #[test]
    fn integer_keys_are_read_back() {
        assert_eq!(parse_key::<i64>("42"), Some(42));
        assert_eq!(parse_key::<u64>("7"), Some(7));
    }

    #[test]
    fn text_keys_are_read_back() {
        assert_eq!(parse_key::<String>("abc"), Some("abc".to_owned()));
        assert_eq!(parse_key::<String>("42"), Some("42".to_owned()));
    }

    #[test]
    fn a_key_of_the_wrong_type_is_none() {
        assert_eq!(parse_key::<i64>("abc"), None);
    }
}
