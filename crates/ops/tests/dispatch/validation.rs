use super::*;

fn limit_maximum(schema: &serde_json::Value) -> serde_json::Value {
    let limit = &schema["properties"]["limit"];
    limit
        .get("maximum")
        .cloned()
        .or_else(|| {
            limit["anyOf"].as_array().and_then(|variants| {
                variants
                    .iter()
                    .find_map(|variant| variant.get("maximum").cloned())
            })
        })
        .unwrap_or(serde_json::Value::Null)
}

#[test]
fn request_log_limit_schemas_match_the_validation_bounds() {
    let (_, list, _) = xboct_log_ops::operation_schema("request_log_list").unwrap();
    assert_eq!(limit_maximum(&list), json!(200));
    let (_, export, _) = xboct_log_ops::operation_schema("request_log_export").unwrap();
    assert_eq!(limit_maximum(&export), json!(10000));
}

fn allows_string_and_null(property: &serde_json::Value) -> bool {
    property["type"]
        .as_array()
        .is_some_and(|types| types.contains(&json!("string")) && types.contains(&json!("null")))
}

#[test]
fn documents_update_schema_keeps_source_file_nullable() {
    let (_, schema, _) = xboct_log_ops::operation_schema("documents_update").unwrap();
    assert!(allows_string_and_null(&schema["properties"]["source_file"]));
    assert!(allows_string_and_null(
        &schema["$defs"]["DocumentPatch"]["properties"]["source_file"]
    ));
}
