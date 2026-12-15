use serde_json::Value;
use serde_path_to_error::{Error, Path, Segment};
use xboct_log_core::AppError;

use crate::{Op, schema};

const LINK_HINTS: &[(&str, &str)] = &[
    (
        "blocked_by",
        "use tasks_add_blocker to add a blocker to the task",
    ),
    (
        "blocks",
        "use tasks_add_blocker with the roles swapped to add a blocked task",
    ),
    ("relates_to", "use tasks_add_link to relate two tasks"),
    ("duplicates", "use tasks_add_link to mark a duplicate"),
];

pub fn parse_input<O: Op>(name: &str, value: Value) -> Result<O::Input, AppError> {
    serde_path_to_error::deserialize(value)
        .map_err(|error: Error<serde_json::Error>| AppError::validation(explain(name, &error)))
}

fn explain(name: &str, error: &Error<serde_json::Error>) -> String {
    let message = error.to_string();
    let inner = error.inner().to_string();
    if !inner.starts_with("unknown field") {
        return message;
    }
    let key = path_key(error.path()).or_else(|| message_key(&inner).map(str::to_string));
    let Some(key) = key else {
        return message;
    };
    enrich(message, &key, &allowed_fields(name, error.path()))
}

fn enrich(mut message: String, key: &str, allowed: &[String]) -> String {
    if let Some((_, hint)) = LINK_HINTS.iter().find(|(field, _)| *field == key) {
        message.push_str(&format!(": {hint}"));
    }
    if let Some(guess) = suggestion(key, allowed) {
        message.push_str(&format!(" Did you mean `{guess}`?"));
    }
    if !allowed.is_empty() {
        message.push_str(&format!("; allowed fields: {}", allowed.join(", ")));
    }
    message
}

fn path_key(path: &Path) -> Option<String> {
    match path.iter().next_back()? {
        Segment::Map { key } => Some(key.clone()),
        _ => None,
    }
}

fn message_key(message: &str) -> Option<&str> {
    let rest = message.strip_prefix("unknown field `")?;
    let (key, _) = rest.split_once('`')?;
    Some(key)
}

fn allowed_fields(name: &str, path: &Path) -> Vec<String> {
    let Some(schemas) = crate::operation_schema(name) else {
        return Vec::new();
    };
    properties(schema_at(&schemas.input, path))
}

fn properties(schema: &Value) -> Vec<String> {
    schema
        .get("properties")
        .and_then(Value::as_object)
        .map(|properties| properties.keys().cloned().collect())
        .unwrap_or_default()
}

fn schema_at<'a>(root: &'a Value, path: &Path) -> &'a Value {
    let mut current = root;
    for segment in path {
        current = match segment {
            Segment::Map { key } => current
                .get("properties")
                .and_then(Value::as_object)
                .and_then(|properties| properties.get(key))
                .unwrap_or(current),
            Segment::Seq { .. } => current.get("items").unwrap_or(current),
            Segment::Enum { .. } | Segment::Unknown => current,
        };
        current = schema::deref(current, root);
    }
    current
}

fn suggestion<'a>(key: &str, allowed: &'a [String]) -> Option<&'a str> {
    let suffix = format!("_{key}");
    let endings: Vec<&String> = allowed
        .iter()
        .filter(|name| name.ends_with(&suffix))
        .collect();
    if endings.len() == 1 {
        return Some(endings[0]);
    }
    let mut nearest: Option<(&String, usize)> = None;
    for name in allowed {
        let distance = edit_distance(key, name);
        if distance <= 2 && nearest.is_none_or(|(_, best)| distance < best) {
            nearest = Some((name, distance));
        }
    }
    nearest.map(|(name, _)| name.as_str())
}

fn edit_distance(left: &str, right: &str) -> usize {
    let target: Vec<char> = right.chars().collect();
    let mut previous: Vec<usize> = (0..=target.len()).collect();
    let mut current = vec![0; target.len() + 1];
    for (row, source) in left.chars().enumerate() {
        current[0] = row + 1;
        for (column, value) in target.iter().enumerate() {
            let cost = usize::from(source != *value);
            current[column + 1] = (previous[column + 1] + 1)
                .min(current[column] + 1)
                .min(previous[column] + cost);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[target.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::tasks::{TasksCreate, TasksGet, TasksUpdateMany};
    use proptest::prelude::*;

    #[test]
    fn an_unknown_field_gets_a_hint_and_a_replacement() {
        let error = parse_input::<TasksGet>(
            "tasks_get",
            serde_json::json!({"task_id": "LOG-1", "blocked_by": "LOG-2"}),
        )
        .expect_err("unknown field");
        let message = error.message();
        assert!(message.contains("blocked_by"), "{message}");
        assert!(message.contains("tasks_add_blocker"), "{message}");
        assert!(message.contains("allowed fields"), "{message}");
    }

    #[test]
    fn a_relationship_field_inside_a_batch_item_is_reported() {
        let error = parse_input::<TasksUpdateMany>(
            "tasks_update_many",
            serde_json::json!({"items": [{"task_id": "LOG-1", "blocked_by": ["LOG-2"]}]}),
        )
        .expect_err("unknown field");
        let message = error.message();
        assert!(message.contains("items[0]"), "{message}");
        assert!(message.contains("blocked_by"), "{message}");
        assert!(message.contains("tasks_add_blocker"), "{message}");
    }

    #[test]
    fn a_missing_field_is_reported() {
        let error =
            parse_input::<TasksCreate>("tasks_create", serde_json::json!({"project_id": "e2e"}))
                .expect_err("missing title");
        assert!(error.message().contains("title"), "{error}");
    }

    #[test]
    fn a_bad_attachment_carries_the_array_path() {
        let error = parse_input::<TasksCreate>(
            "tasks_create",
            serde_json::json!({
                "project_id": "e2e",
                "title": "Bad file",
                "attachments": [{"filename": "note.txt", "content_base64": "%%%"}]
            }),
        )
        .expect_err("invalid base64");
        let message = error.message();
        assert!(
            message.contains("attachments[0].content_base64"),
            "{message}"
        );
        assert!(message.contains("not valid base64"), "{message}");
    }

    #[test]
    fn an_invalid_enum_carries_the_field_path() {
        let error = parse_input::<TasksCreate>(
            "tasks_create",
            serde_json::json!({"project_id": "e2e", "title": "Bad", "priority": "urgent"}),
        )
        .expect_err("invalid enum");
        let message = error.message();
        assert!(message.contains("priority"), "{message}");
        assert!(message.contains("unknown variant"), "{message}");
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(128))]

        #[test]
        fn a_string_has_zero_distance_to_itself(value in "[a-z]{0,8}") {
            prop_assert_eq!(edit_distance(&value, &value), 0);
        }

        #[test]
        fn distance_is_symmetric(left in "[a-z]{0,8}", right in "[a-z]{0,8}") {
            prop_assert_eq!(edit_distance(&left, &right), edit_distance(&right, &left));
        }

        #[test]
        fn distance_obeys_the_triangle_inequality(
            left in "[a-z]{0,8}",
            middle in "[a-z]{0,8}",
            right in "[a-z]{0,8}"
        ) {
            prop_assert!(
                edit_distance(&left, &right)
                    <= edit_distance(&left, &middle) + edit_distance(&middle, &right)
            );
        }
    }
}
