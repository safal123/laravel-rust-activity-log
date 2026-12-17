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

    /// Activities in any of the logs named `log_names`, newest first.
    pub fn in_logs<S: AsRef<str>>(log_names: &[S]) -> Builder<Self> {
        let names: Vec<String> = log_names.iter().map(|name| name.as_ref().to_owned()).collect();

        Self::query()
            .filter(Self::log_name.is_in(&names))
            .order_by(Self::id.desc())
    }

    /// Activities of one kind, such as `updated` or `exported`, newest first.
    pub fn for_event(event: &str) -> Builder<Self> {
        Self::query().filter(Self::event.eq(event)).order_by(Self::id.desc())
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

    /// What changed, column by column, sorted by column name: each column whose value differs
    /// between [`old`](Self::old) and [`attributes`](Self::attributes). A created model's columns
    /// have no old value, and a deleted model's have no new one.
    pub fn changes(&self) -> Vec<AttributeChange> {
        changes_of(&self.properties)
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

/// One column's change, from [`Activity::changes`].
#[derive(Clone, Debug, PartialEq)]
pub struct AttributeChange {
    pub column: String,
    /// The value before, or `None` when the column had none, as for a created model.
    pub old: Option<Value>,
    /// The value after, or `None` when the column has none, as for a deleted model.
    pub new: Option<Value>,
}

fn changes_of(properties: &Value) -> Vec<AttributeChange> {
    let side = |key: &str| properties.get(key).and_then(Value::as_object);
    let empty = Map::new();
    let new = side("attributes").unwrap_or(&empty);
    let old = side("old").unwrap_or(&empty);

    let mut columns: Vec<&String> = new.keys().chain(old.keys()).collect();
    columns.sort();
    columns.dedup();

    columns
        .into_iter()
        .map(|column| AttributeChange {
            column: column.clone(),
            old: old.get(column).cloned(),
            new: new.get(column).cloned(),
        })
        .filter(|change| change.old != change.new)
        .collect()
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
    use serde_json::json;

    use super::*;

    fn change(column: &str, old: Option<Value>, new: Option<Value>) -> AttributeChange {
        AttributeChange {
            column: column.to_owned(),
            old,
            new,
        }
    }

    #[test]
    fn changes_pair_old_and_new_values() {
        let changes = changes_of(&json!({
            "attributes": { "title": "New", "views": 2 },
            "old": { "title": "Old", "views": 2 },
        }));

        assert_eq!(changes, [change("title", Some(json!("Old")), Some(json!("New")))]);
    }

    #[test]
    fn changes_of_a_created_or_deleted_model_have_one_side() {
        let created = changes_of(&json!({ "attributes": { "title": "Hi" } }));
        let deleted = changes_of(&json!({ "old": { "title": "Hi" } }));

        assert_eq!(created, [change("title", None, Some(json!("Hi")))]);
        assert_eq!(deleted, [change("title", Some(json!("Hi")), None)]);
    }

    #[test]
    fn an_activity_without_changes_has_none() {
        assert!(changes_of(&json!({ "count": 3 })).is_empty());
    }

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
