//! Filling in placeholders such as `:subject.title`, `:causer.name`, and `:properties.count` in
//! an activity's description.

use serde_json::{Map, Value};

/// The values a description's placeholders are filled in from.
pub(crate) struct Sources<'a> {
    pub subject: Option<&'a Map<String, Value>>,
    pub causer: Option<&'a Map<String, Value>>,
    pub properties: &'a Map<String, Value>,
}

/// Replaces each `:subject.<column>`, `:causer.<column>`, and `:properties.<key>` in `text` with
/// its value. Deeper keys, such as `:properties.order.total`, read nested objects.
///
/// A placeholder whose value is missing is left as written, so a typo shows up in the log
/// instead of silently disappearing. A trailing `.` ends the placeholder, so it may end a
/// sentence.
pub(crate) fn replace(text: &str, sources: &Sources<'_>) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(start) = rest.find(':') {
        output.push_str(&rest[..start]);
        let after = &rest[start + 1..];

        let length = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
            .unwrap_or(after.len());
        let name = after[..length].trim_end_matches('.');

        match lookup(name, sources) {
            Some(value) => output.push_str(&value),
            None => {
                output.push(':');
                output.push_str(name);
            }
        }

        rest = &after[name.len()..];
    }

    output.push_str(rest);
    output
}

fn lookup(name: &str, sources: &Sources<'_>) -> Option<String> {
    let mut path = name.split('.');

    let root = match path.next()? {
        "subject" => sources.subject?,
        "causer" => sources.causer?,
        "properties" => sources.properties,
        _ => return None,
    };

    let mut value = root.get(path.next()?)?;
    for key in path {
        value = value.as_object()?.get(key)?;
    }

    Some(match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn fill(text: &str) -> String {
        let subject = json!({ "title": "Fix login", "views": 3, "body": null });
        let causer = json!({ "name": "Ada" });
        let properties = json!({ "count": 2, "order": { "total": "9.50" } });

        replace(
            text,
            &Sources {
                subject: subject.as_object(),
                causer: causer.as_object(),
                properties: properties.as_object().unwrap(),
            },
        )
    }

    #[test]
    fn subject_causer_and_property_values_are_filled_in() {
        assert_eq!(
            fill(":causer.name renamed :subject.title (:properties.count)"),
            "Ada renamed Fix login (2)"
        );
    }

    #[test]
    fn nested_properties_are_read() {
        assert_eq!(fill("Paid :properties.order.total"), "Paid 9.50");
    }

    #[test]
    fn a_trailing_period_ends_the_placeholder() {
        assert_eq!(fill("Updated by :causer.name."), "Updated by Ada.");
    }

    #[test]
    fn numbers_and_nulls_are_written_plainly() {
        assert_eq!(fill(":subject.views views, body [:subject.body]"), "3 views, body []");
    }

    #[test]
    fn unknown_placeholders_and_other_colons_are_left_alone() {
        assert_eq!(
            fill("At 10:30 :subject.missing :nope.x"),
            "At 10:30 :subject.missing :nope.x"
        );
        assert_eq!(fill("ends with a colon:"), "ends with a colon:");
    }

    #[test]
    fn a_missing_source_leaves_its_placeholders() {
        let properties = Map::new();
        let sources = Sources {
            subject: None,
            causer: None,
            properties: &properties,
        };

        assert_eq!(
            replace(":subject.title by :causer.name", &sources),
            ":subject.title by :causer.name"
        );
    }
}
