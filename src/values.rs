//! Turning a model's column values into the JSON an activity stores.

use laravel::db::Value;
use laravel::model::Model;
use serde::Serialize;
use serde_json::{Map, Value as Json};

/// The JSON for one column value, as the database stores it.
///
/// Binary columns are summarized by their length rather than stored, since bytes in a log are
/// rarely readable and can be large.
pub(crate) fn to_json(value: &Value<'_>) -> Json {
    match value {
        Value::Boolean(value) => json(value),
        Value::SmallInteger(value) => json(value),
        Value::Integer(value) => json(value),
        Value::BigInteger(value) => json(value),
        Value::UnsignedInteger(value) => json(value),
        Value::Real(value) => json(value),
        Value::Double(value) => json(value),
        Value::Text(value) => json(value),
        Value::Binary(value) => value
            .as_ref()
            .map_or(Json::Null, |bytes| Json::String(format!("[{} bytes]", bytes.len()))),
        Value::Date(value) => json(value),
        Value::Time(value) => json(value),
        Value::DateTime(value) => json(value),
        Value::Timestamp(value) => json(value),
        Value::Decimal(value) => json(value),
        Value::Json(value) => json(value),
        Value::Uuid(value) => json(value),
        Value::Ulid(value) => json(value),
        Value::Vector(value) => json(value),
        _ => Json::Null,
    }
}

fn json(value: &impl Serialize) -> Json {
    serde_json::to_value(value).unwrap_or(Json::Null)
}

/// Every column of `model` that `keep` accepts, by column name.
pub(crate) fn attributes<M: Model>(model: &M, keep: impl Fn(&str) -> bool) -> Map<String, Json> {
    M::META
        .columns
        .iter()
        .filter(|field| keep(field.name))
        .map(|field| (field.name.to_owned(), to_json(&(field.value)(model))))
        .collect()
}

/// The model's key as text, which is how activities store keys of every type.
pub(crate) fn key_of<M: Model>(model: &M) -> String {
    M::META.key.get(model).to_string()
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::*;

    #[test]
    fn plain_values_become_their_json() {
        assert_eq!(to_json(&Value::Boolean(Some(true))), Json::Bool(true));
        assert_eq!(to_json(&Value::BigInteger(Some(42))), serde_json::json!(42));
        assert_eq!(
            to_json(&Value::Text(Some(Cow::Borrowed("hi")))),
            serde_json::json!("hi")
        );
    }

    #[test]
    fn null_values_become_json_null() {
        assert_eq!(to_json(&Value::Text(None)), Json::Null);
        assert_eq!(to_json(&Value::BigInteger(None)), Json::Null);
        assert_eq!(to_json(&Value::Binary(None)), Json::Null);
    }

    #[test]
    fn bytes_are_summarized_not_stored() {
        let value = Value::Binary(Some(Cow::Borrowed(&[1, 2, 3])));

        assert_eq!(to_json(&value), serde_json::json!("[3 bytes]"));
    }
}
