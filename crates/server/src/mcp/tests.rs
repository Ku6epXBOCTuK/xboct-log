use super::*;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use serde_json::Map;
use tower::ServiceExt;
use xboct_log_core::{AuthError, Config, DataDir, Events, InputProblem, OpsError};

async fn backlog() -> Backlog {
    let db = Db::open(":memory:").await.unwrap();
    db.migrate().await.unwrap();
    let config = Config::from_lookup(DataDir::new(".").unwrap(), |name| {
        (name == "XBOCT_LOG_BACKUP_DISABLED").then(|| "1".to_string())
    })
    .unwrap();
    Backlog::new(
        Arc::new(db),
        Arc::new(config),
        Arc::new(Events::new()),
        "test-instance".to_owned(),
    )
}

#[test]
fn tool_bodies_match_openapi_and_have_no_placeholders() {
    let document = crate::openapi::document();
    for info in metadata().into_iter().filter(|info| !info.webhook) {
        assert!(
            !info.doc.body.contains("{{"),
            "{} still has a placeholder",
            info.name
        );
        let path = format!("/api/{}", info.name);
        let description = document["paths"][path.as_str()]["post"]["description"]
            .as_str()
            .unwrap_or_default();
        assert_eq!(
            description, info.doc.body,
            "{} description differs",
            info.name
        );
    }
}

#[test]
fn lists_every_tool_with_brief_descriptions_for_rare_ones() {
    let listed = tools().unwrap();
    let names: Vec<String> = listed.iter().map(|tool| tool.name.to_string()).collect();
    assert_eq!(
        names.len(),
        metadata().iter().filter(|info| info.mcp).count() + 3
    );
    for expected in [
        "tasks_list",
        "plans_notes_add",
        "tasks_delete",
        "plans_notes_delete",
        "attachments_read",
        "xboct_log_tool_description",
        "xboct_log_call",
    ] {
        assert!(names.iter().any(|name| name == expected), "{expected}");
    }

    let find = |name: &str| {
        listed
            .iter()
            .find(|tool| tool.name == name)
            .unwrap_or_else(|| panic!("{name} is listed"))
    };
    let common = find("tasks_list");
    let doc = metadata()
        .into_iter()
        .find(|info| info.name == "tasks_list")
        .unwrap()
        .doc;
    let expected = brief_description("tasks_list", doc.summary);
    assert_eq!(common.description.as_deref(), Some(expected.as_str()));
    assert!(common.output_schema.is_some());
    assert!(common.input_schema.contains_key("properties"));

    let create = find("tasks_create");
    let create_doc = metadata()
        .into_iter()
        .find(|info| info.name == "tasks_create")
        .unwrap()
        .doc;
    assert_eq!(
        create.description.as_deref(),
        Some(brief_description("tasks_create", create_doc.summary).as_str())
    );
    let (input, _) = tool_schema("tasks_create").expect("tasks_create schema");
    assert_eq!(
        create.input_schema["properties"]["tags"]["description"].as_str(),
        input["properties"]["tags"]["description"].as_str()
    );

    let rare = find("tasks_delete");
    let brief = rare.description.as_deref().unwrap();
    assert!(brief.contains("Get the argument schema"), "{brief}");
    assert_eq!(
        &*rare.input_schema,
        json!({"type":"object"}).as_object().unwrap()
    );
    assert!(rare.output_schema.is_none());

    let attachment = find("attachments_read");
    assert!(
        attachment
            .description
            .as_deref()
            .unwrap()
            .contains("xboct_log_tool_description")
    );
    assert!(attachment.output_schema.is_none());
}

#[test]
fn instructions_cover_every_tool_and_everyday_arguments() {
    let text = mcp_text::build_instructions(&tool_names(), &everyday_arguments());
    for info in metadata().into_iter().filter(|info| info.mcp) {
        assert!(
            text.contains(&format!("- {}: ", info.name)),
            "{} is named in the instructions",
            info.name
        );
    }
    for name in [
        "attachments_read",
        "xboct_log_tool_description",
        "xboct_log_call",
    ] {
        assert!(text.contains(&format!("- {name}: ")), "{name}");
    }
    for info in metadata().into_iter().filter(|info| info.mcp && !info.lazy) {
        let (input, _) = tool_schema(info.name).expect("everyday schema");
        let line = text
            .lines()
            .find(|line| line.starts_with(&format!("- {}(", info.name)))
            .unwrap_or_else(|| panic!("{} arguments are listed", info.name));
        for field in input["required"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            assert!(
                line.contains(&format!("{field}: ")),
                "{} lists required {field}: {line}",
                info.name
            );
        }
    }
}

#[tokio::test]
async fn handshake_instructions_are_independent_of_tags() {
    let plain = backlog().await;
    let tagged = backlog().await;
    sqlx::query("INSERT INTO tags (name, archived, created_at) VALUES ('refactor', 0, '2026-01-01T00:00:00.000Z')")
        .execute(tagged.db.pool())
        .await
        .unwrap();
    assert_eq!(
        plain.get_info().instructions,
        tagged.get_info().instructions
    );
}

#[tokio::test]
async fn tags_dictionary_reflects_created_tags() {
    let backlog = backlog().await;
    sqlx::query("INSERT INTO tags (name, archived, created_at) VALUES ('refactor', 0, '2026-01-01T00:00:00.000Z')")
        .execute(backlog.db.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO tags (name, archived, created_at) VALUES ('old', 1, '2026-01-01T00:00:00.000Z')")
        .execute(backlog.db.pool())
        .await
        .unwrap();

    let (_, _, result) = backlog
        .call_named("tags_dictionary", json!({}), &RequestMeta::fixture())
        .await;
    assert_eq!(result.is_error, None);
    let payload = result.structured_content.unwrap();
    let items = payload["items"].as_array().expect("dictionary items");
    assert!(items.iter().any(|tag| tag.as_str() == Some("refactor")));
    assert!(!items.iter().any(|tag| tag.as_str() == Some("old")));
}

#[tokio::test]
async fn tool_description_and_call_reach_rare_tools() {
    let backlog = backlog().await;
    let (name, _, result) = backlog
        .call_named(
            "xboct_log_tool_description",
            json!({"query": "restore deleted task"}),
            &RequestMeta::fixture(),
        )
        .await;
    assert_eq!(name, "xboct_log_tool_description");
    assert_eq!(result.is_error, None);
    let payload = result.structured_content.unwrap();
    let items = payload["items"].as_array().unwrap();
    assert!(items.iter().any(|item| item["name"] == "tasks_restore"));
    assert!(items.iter().any(|item| {
        item["params"]
            .as_array()
            .is_some_and(|params| params.iter().any(|param| param["name"] == "task_id"))
    }));

    let (_, _, result) = backlog
        .call_named(
            "xboct_log_tool_description",
            json!({"query": "attachment file"}),
            &RequestMeta::fixture(),
        )
        .await;
    let payload = result.structured_content.unwrap();
    assert!(
        payload["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["name"] == "attachments_read")
    );

    let (_, _, result) = backlog
        .call_named(
            "xboct_log_tool_description",
            json!({"query": "tasks_delete"}),
            &RequestMeta::fixture(),
        )
        .await;
    let payload = result.structured_content.unwrap();
    let item = &payload["items"][0];
    let doc = metadata()
        .into_iter()
        .find(|info| info.name == "tasks_delete")
        .unwrap()
        .doc;
    assert_eq!(item["name"], "tasks_delete");
    assert_eq!(item["summary"], doc.summary);
    assert_eq!(item["body"], doc.body);

    let (_, _, result) = backlog
        .call_named(
            "xboct_log_tool_description",
            json!({"query": "tasks_create"}),
            &RequestMeta::fixture(),
        )
        .await;
    let payload = result.structured_content.unwrap();
    let description = payload["items"][0]["body"].as_str().unwrap_or_default();
    assert!(description.contains("tags_dictionary"), "{description}");

    let (_, _, result) = backlog
        .call_named(
            "xboct_log_tool_description",
            json!({"query": "tasks_get"}),
            &RequestMeta::fixture(),
        )
        .await;
    let payload = result.structured_content.unwrap();
    let items = payload["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["name"], "tasks_get");

    let (name, args, result) = backlog
        .call_named(
            "xboct_log_call",
            json!({"tool": "request_log_list", "args": {}}),
            &RequestMeta::fixture(),
        )
        .await;
    assert_eq!(name, "request_log_list");
    assert_eq!(args, json!({}));
    assert_eq!(result.is_error, None);

    let (_, _, result) = backlog
        .call_named(
            "xboct_log_call",
            json!({"tool": "tasks_delete"}),
            &RequestMeta::fixture(),
        )
        .await;
    assert_eq!(result.is_error, Some(true));
}

#[test]
fn publishes_the_operation_filter_as_a_string() {
    let (input, _) = tool_schema("activity_list").expect("activity_list schema");
    let op = xboct_log_ops::schema::deref(&input["properties"]["op"], &input);
    assert_eq!(op["type"], json!(["string", "null"]));
    assert!(
        op["description"]
            .as_str()
            .is_some_and(|text| text.contains("tasks_update"))
    );
}

#[test]
fn reads_the_error_kind_and_message_from_a_failed_call() {
    let result = failure(&AppError::from(OpsError::InputInvalid {
        problem: InputProblem::new("bad input".to_string()),
    }));
    assert_eq!(
        failure_details(&result),
        Some(("validation".to_string(), "bad input".to_string()))
    );
    assert_eq!(failure_details(&success(json!({"ok": true}))), None);
}

#[test]
fn a_contextual_error_carries_its_step_in_structured_content() {
    let result = failure(&AppError::batch_step(
        1,
        "tasks_close",
        AppError::from(AuthError::UserNotFound {
            id: "user-1".to_string(),
        }),
    ));
    let payload = result.structured_content.unwrap();
    assert_eq!(payload["error"]["index"], "1");
    assert_eq!(payload["error"]["tool"], "tasks_close");
    assert_eq!(payload["error"]["kind"], "not_found");
    assert_eq!(
        payload["error"]["message"],
        "batch step 1 (tasks_close): user user-1 not found"
    );
}

#[tokio::test]
async fn a_failed_batch_reports_the_step_through_mcp() {
    let backlog = backlog().await;
    let (_, _, result) = backlog
        .call_named(
            "xboct_log_batch",
            json!({"calls": [
                {"tool": "tasks_close", "args": {"task_id": "LOG-999", "reason": "fixed"}}
            ]}),
            &RequestMeta::fixture(),
        )
        .await;
    assert_eq!(
        result.is_error,
        Some(true),
        "batch result: {:?}",
        result.structured_content
    );
    let payload = result.structured_content.unwrap();
    assert_eq!(payload["error"]["index"], "0", "payload: {payload}");
    assert_eq!(
        payload["error"]["tool"], "tasks_close",
        "payload: {payload}"
    );
    assert_eq!(payload["error"]["kind"], "not_found", "payload: {payload}");
    assert!(
        payload["error"]["message"]
            .as_str()
            .is_some_and(|text| text.starts_with("batch step 0 (tasks_close):")),
        "payload: {payload}"
    );
}

#[test]
fn create_many_item_schema_documents_required_fields_and_example() {
    let (input, _) = tool_schema("tasks_create_many").expect("tasks_create_many schema");
    let items = &input["properties"]["items"];
    let description = items["description"].as_str().unwrap_or_default();
    assert!(
        description.contains("\"items\":[{\"project_id\":\"brul\""),
        "items description: {description}"
    );
    let item = xboct_log_ops::schema::deref(&items["items"], &input);
    let required = item["required"].as_array().expect("item required fields");
    assert!(
        required
            .iter()
            .any(|field| field.as_str() == Some("project_id"))
    );
    assert!(required.iter().any(|field| field.as_str() == Some("title")));
}

#[tokio::test]
async fn call_named_rejects_relationship_fields_in_batch_items() {
    let backlog = backlog().await;
    let (_, _, result) = backlog
        .call_named(
            "tasks_update_many",
            json!({"items": [{"task_id": "LOG-1", "blocked_by": ["LOG-2"]}]}),
            &RequestMeta::fixture(),
        )
        .await;
    let (kind, message) = failure_details(&result).expect("validation error");
    assert_eq!(kind, "validation");
    assert!(message.contains("blocked_by"), "{message}");
    assert!(message.contains("items[0]"), "{message}");
    assert!(message.contains("tasks_add_blocker"), "{message}");
}

#[tokio::test]
async fn call_named_reports_open_blockers_when_setting_a_status() {
    let backlog = backlog().await;
    let (_, _, created) = backlog
        .call_named(
            "projects_create",
            json!({"name": "Log", "prefix": "LOG"}),
            &RequestMeta::fixture(),
        )
        .await;
    assert_eq!(created.is_error, None, "projects_create failed");
    let project_id = created.structured_content.unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    for (op, args) in [
        (
            "tasks_create",
            json!({"project_id": &project_id, "title": "Blocker"}),
        ),
        (
            "tasks_create",
            json!({"project_id": &project_id, "title": "Blocked"}),
        ),
        (
            "tasks_add_blocker",
            json!({"task_id": "LOG-2", "blocked_by": "LOG-1"}),
        ),
    ] {
        let (_, _, result) = backlog.call_named(op, args, &RequestMeta::fixture()).await;
        assert_eq!(result.is_error, None, "{op} failed");
    }

    let (_, _, result) = backlog
        .call_named(
            "tasks_update",
            json!({"task_id": "LOG-2", "status": "in-progress"}),
            &RequestMeta::fixture(),
        )
        .await;
    let (kind, message) = failure_details(&result).expect("validation error");
    assert_eq!(kind, "validation");
    assert!(
        message.contains("task LOG-2 has open blocked_by [LOG-1]"),
        "{message}"
    );
    assert!(message.contains("tasks_close"), "{message}");
    assert!(!message.contains("tasks_remove_blocker"), "{message}");
    assert!(message.contains("in-progress"), "{message}");
}

#[tokio::test]
async fn rest_and_mcp_validate_arguments_identically() {
    let backlog = backlog().await;
    let auth_dir = xboct_log_test_support::scratch_dir("mcp-rest-auth");
    let mut auth_config = (*backlog.config).clone();
    auth_config.data = DataDir::new(&auth_dir).unwrap();
    let runtime = crate::auth::AuthRuntime::open(
        &auth_config,
        Arc::new(crate::accounts::DatabaseProjects::new(backlog.db.clone())),
    )
    .await
    .unwrap();
    let auth = runtime.auth();
    let web_dir = xboct_log_test_support::scratch_dir("mcp-rest-web");
    xboct_log_test_support::write_web(&web_dir);
    let accounts = runtime.accounts();
    let state = crate::AppState {
        db: backlog.db.clone(),
        config: backlog.config.clone(),
        events: backlog.events.clone(),
        sessions: Arc::new(crate::SqliteSessionStore::open(":memory:").await.unwrap()),
        auth,
        accounts,
        oauth: crate::oauth::OAuthRuntime::production(
            crate::oauth::PublicOrigin::parse("http://127.0.0.1:45883").unwrap(),
        ),
        web: Arc::new(crate::WebDir::open(web_dir).unwrap()),
        instance_id: "test-instance".to_owned(),
    };
    let args = json!({
        "project_id": "e2e",
        "title": "Bad priority",
        "priority": "urgent",
        "nope": 1
    });

    let response = crate::app(state, true)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tasks_create")
                .body(Body::from(args.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let rest: Value = serde_json::from_slice(&bytes).unwrap();

    let (_, _, result) = backlog
        .call_named("tasks_create", args, &RequestMeta::fixture())
        .await;
    let (mcp_kind, mcp_message) = failure_details(&result).expect("validation error");
    assert_eq!(rest["kind"], mcp_kind);
    assert_eq!(rest["message"], mcp_message);
}

fn assert_refs_resolve(schema: &Map<String, Value>, name: &str) {
    let mut refs = Vec::new();
    collect_refs(&Value::Object(schema.clone()), &mut refs);
    let defs = schema.get("$defs").and_then(Value::as_object);
    for reference in refs {
        let Some(target) = reference.strip_prefix("#/$defs/") else {
            continue;
        };
        assert!(
            defs.is_some_and(|defs| defs.contains_key(target)),
            "{name} has unresolved $ref {reference}"
        );
    }
}

fn collect_refs(value: &Value, refs: &mut Vec<String>) {
    match value {
        Value::Object(object) => {
            if let Some(reference) = object.get("$ref").and_then(Value::as_str) {
                refs.push(reference.to_string());
            }
            for nested in object.values() {
                collect_refs(nested, refs);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_refs(item, refs);
            }
        }
        _ => {}
    }
}

#[tokio::test]
async fn every_tool_schema_resolves_its_definitions() {
    for tool in tools().expect("tool definitions") {
        assert_refs_resolve(&tool.input_schema, &tool.name);
        if let Some(output) = &tool.output_schema {
            assert_refs_resolve(output, &tool.name);
        }
    }
}
