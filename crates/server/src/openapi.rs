use serde_json::{Map, Value, json};
use xboct_log_core::contract_constants;
use xboct_log_ops::Kind;
use xboct_log_ops::schema::{self, Surface};
use xboct_log_ops::{metadata, operation_schema};

use crate::contract::ErrorBody;
use crate::routes::{self, RouteAccess, Transport};

pub fn document() -> Value {
    let mut paths = Map::new();
    let mut defs = Map::new();
    let mut operations = Map::new();
    for info in metadata() {
        let Some(schemas) = operation_schema(info.name) else {
            continue;
        };
        let kind = kind_name(info.kind);
        let path = if info.webhook {
            "/api/hook".to_owned()
        } else {
            format!("/api/{}", info.name)
        };
        let name = path
            .strip_prefix("/api/")
            .expect("operation path")
            .to_owned();
        operations.insert(name, json!(kind));
        if info.webhook {
            continue;
        }
        let input = schema::publish(schemas.input, Surface::OpenApi { defs: &mut defs });
        let output = schema::publish(schemas.output, Surface::OpenApi { defs: &mut defs });
        paths.insert(
            path,
            json!({
                "post": {
                    "operationId": info.name,
                    "summary": info.doc.summary,
                    "description": info.doc.body,
                    "requestBody": {
                        "required": true,
                        "content": {"application/json": {"schema": input}},
                    },
                    "responses": {
                        "200": {
                            "description": "The result of the operation",
                            "content": {"application/json": {"schema": output}},
                        },
                        "400": error_response("The input is not valid"),
                        "401": error_response("Sign in is required"),
                        "403": error_response("The caller lacks permission"),
                        "404": error_response("The thing does not exist"),
                        "409": error_response("The change clashes with the current state"),
                        "500": error_response("The operation failed"),
                    },
                    "x-xboct-kind": kind,
                }
            }),
        );
    }

    for route in routes::ROUTES {
        let Transport::Json(api) = &route.transport else {
            continue;
        };
        let Some(method) = route.method.openapi() else {
            continue;
        };
        let mut operation = Map::new();
        operation.insert("operationId".to_owned(), json!(api.operation_id));
        operation.insert("summary".to_owned(), json!(api.summary));
        if let Some(request) = api.request {
            let input = schema::publish(request(), Surface::OpenApi { defs: &mut defs });
            operation.insert(
                "requestBody".to_owned(),
                json!({
                    "required": true,
                    "content": {"application/json": {"schema": input}},
                }),
            );
        }
        let output = schema::publish((api.response)(), Surface::OpenApi { defs: &mut defs });
        let mut responses = Map::new();
        responses.insert(
            "200".to_owned(),
            json!({
                "description": "The result of the operation",
                "content": {"application/json": {"schema": output}},
            }),
        );
        for (status, description) in api.errors {
            responses.insert(status.to_string(), error_response(description));
        }
        operation.insert("responses".to_owned(), Value::Object(responses));
        if route.access == RouteAccess::Public {
            operation.insert("security".to_owned(), json!([]));
        }
        operation.insert("x-xboct-kind".to_owned(), json!(api.kind.as_str()));
        let parameters: Vec<Value> = route
            .path
            .split('/')
            .filter_map(|segment| segment.strip_prefix('{')?.strip_suffix('}'))
            .map(|name| {
                json!({
                    "name": name,
                    "in": "path",
                    "required": true,
                    "schema": {"type": "string"},
                })
            })
            .collect();
        if !parameters.is_empty() {
            operation.insert("parameters".to_owned(), json!(parameters));
        }
        let mut path_item = paths
            .remove(route.path)
            .and_then(|value| match value {
                Value::Object(map) => Some(map),
                _ => None,
            })
            .unwrap_or_default();
        path_item.insert(method.to_owned(), Value::Object(operation));
        paths.insert(route.path.to_owned(), Value::Object(path_item));
    }

    let error = schema::publish(
        schema_of::<ErrorBody>(),
        Surface::OpenApi { defs: &mut defs },
    );
    let mut schemas = Map::new();
    schemas.insert("Error".to_string(), error);
    for (name, schema) in defs {
        schemas.entry(name).or_insert(schema);
    }

    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "xboct-log",
            "version": env!("CARGO_PKG_VERSION"),
        },
        "x-xboct-constants": json!(contract_constants()),
        "x-xboct-operations": json!(operations),
        "security": [
            {"sessionCookie": []},
            {"bearerToken": []},
        ],
        "paths": Value::Object(paths),
        "components": {
            "securitySchemes": {
                "sessionCookie": {
                    "type": "apiKey",
                    "in": "header",
                    "name": "Cookie",
                    "description": "xboct_session=<token>; the browser sets it on login",
                },
                "bearerToken": {
                    "type": "http",
                    "scheme": "bearer",
                    "description": "A session token from POST /api/auth/login or a named machine token from 'user token create', also accepted in x-xboct-token; on /api/hook only a project hook token from webhook_tokens_create",
                },
            },
            "schemas": Value::Object(schemas),
        },
    })
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Query => "query",
        Kind::Command => "command",
    }
}

fn schema_of<T: schemars::JsonSchema>() -> Value {
    xboct_log_ops::schema_of::<T>()
}

fn error_response(description: &str) -> Value {
    json!({
        "description": description,
        "content": {
            "application/json": {
                "schema": {"$ref": "#/components/schemas/Error"},
            }
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn describes_every_operation_on_its_own_path() {
        let document = document();
        let paths = document["paths"].as_object().unwrap();
        let operation_paths = metadata().iter().filter(|info| !info.webhook).count();
        let json_routes: BTreeSet<&str> = routes::ROUTES
            .iter()
            .filter(|route| matches!(route.transport, Transport::Json(_)))
            .map(|route| route.path)
            .collect();
        assert_eq!(paths.len(), operation_paths + json_routes.len());
        for info in metadata() {
            let kind = if info.kind == Kind::Query {
                "query"
            } else {
                "command"
            };
            assert_eq!(document["x-xboct-operations"][info.name], json!(kind));
            if info.webhook {
                continue;
            }
            let path = &paths[&format!("/api/{}", info.name)];
            let post = &path["post"];
            assert_eq!(post["operationId"], info.name);
            assert_eq!(post["x-xboct-kind"], json!(kind));
            let input = &post["requestBody"]["content"]["application/json"]["schema"];
            assert!(input["$schema"].is_null(), "{} keeps $schema", info.name);
            let output = &post["responses"]["200"]["content"]["application/json"]["schema"];
            assert!(!output.is_null(), "{} has no output schema", info.name);
        }
        for name in [
            "projects_list",
            "scopes_list",
            "scopes_project_ids",
            "attachments_list",
            "attachments_deleted_list",
        ] {
            let output = &paths[&format!("/api/{name}")]["post"]["responses"]["200"]["content"]["application/json"]
                ["schema"];
            assert!(
                output["properties"]["items"].is_object(),
                "{name} does not describe an items field"
            );
        }
        assert_eq!(document["components"]["schemas"]["Error"]["type"], "object");
        assert_eq!(
            document["components"]["schemas"]["Error"]["properties"]["reason"]["$ref"],
            json!("#/components/schemas/ConflictReason")
        );
        assert_eq!(
            document["components"]["schemas"]["ConflictReason"]["enum"],
            json!(["stale_version"])
        );
        assert_eq!(
            document["components"]["securitySchemes"]["sessionCookie"]["name"],
            "Cookie"
        );
        assert_eq!(
            document["components"]["securitySchemes"]["bearerToken"]["scheme"],
            "bearer"
        );
        assert_eq!(document["x-xboct-operations"].get("health"), None);
        for name in ["auth_state", "auth_login", "auth_logout"] {
            assert_eq!(document["x-xboct-operations"].get(name), None);
        }
        assert_eq!(
            document["paths"]["/api/tasks_list"]["post"]["responses"]["401"]["description"],
            "Sign in is required"
        );
    }

    #[test]
    fn json_routes_follow_their_descriptors() {
        let document = document();
        for route in routes::ROUTES {
            let Transport::Json(api) = &route.transport else {
                continue;
            };
            let method = route.method.openapi().unwrap();
            let operation = &document["paths"][route.path][method];
            assert_eq!(operation["operationId"], api.operation_id);
            let parameters: Vec<&str> = route
                .path
                .split('/')
                .filter_map(|part| part.strip_prefix('{')?.strip_suffix('}'))
                .collect();
            if parameters.is_empty() {
                assert!(operation.get("parameters").is_none(), "{}", route.path);
            } else {
                let described = operation["parameters"].as_array().unwrap();
                assert_eq!(described.len(), parameters.len(), "{}", route.path);
                for (parameter, name) in described.iter().zip(parameters) {
                    assert_eq!(parameter["name"], name);
                    assert_eq!(parameter["in"], "path");
                    assert_eq!(parameter["required"], true);
                }
            }
            assert_eq!(operation["x-xboct-kind"], api.kind.as_str());
            if route.access == RouteAccess::Public {
                assert_eq!(operation["security"], json!([]), "{}", route.path);
            } else {
                assert!(operation.get("security").is_none(), "{}", route.path);
            }
        }
        let paths = &document["paths"];
        assert_eq!(paths["/api/health"]["get"]["operationId"], "health");
        assert!(paths["/api/health"].get("post").is_none());
        assert_eq!(paths["/api/health"]["get"]["x-xboct-kind"], "query");
        assert_eq!(paths["/api/auth/state"]["get"]["operationId"], "auth_state");
        assert_eq!(
            paths["/api/auth/login"]["post"]["operationId"],
            "auth_login"
        );
        assert_eq!(
            paths["/api/auth/logout"]["post"]["operationId"],
            "auth_logout"
        );
        assert_eq!(paths["/api/hook"]["post"]["operationId"], "hook");
    }

    #[test]
    fn publishes_service_constants_for_the_frontend_contract() {
        let document = document();
        let constants = &document["x-xboct-constants"];
        assert_eq!(
            constants["statuses"],
            json!(xboct_log_core::Status::ALL.map(xboct_log_core::Status::as_str))
        );
        assert_eq!(constants["statusByReason"]["fixed"], "done");
        assert_eq!(constants["statusByReason"]["wontfix"], "cancelled");
        assert_eq!(constants["inboxProjectId"], "inbox");
        assert_eq!(constants["inboxProjectPrefix"], "INB");
        assert_eq!(constants["reservedProjectPrefixes"], json!(["PL"]));
        assert_eq!(
            constants["conflictReasons"]["StaleVersion"],
            "stale_version"
        );
        assert_eq!(constants["blockedReasonMaxLength"], 200);
        assert_eq!(constants["clientHeader"], "x-xboct-client");
        assert_eq!(
            constants["statusRanks"]["cancelled"],
            xboct_log_core::Status::Cancelled.rank()
        );
        assert_eq!(
            constants["priorityRanks"]["critical"],
            xboct_log_core::Priority::Critical.rank()
        );
    }

    #[test]
    fn publishes_the_operation_name_filter_as_a_string() {
        let document = document();
        let request = &document["paths"]["/api/activity_list"]["post"]["requestBody"]["content"]["application/json"]
            ["schema"];
        let op = schema::deref(&request["properties"]["op"], request);
        assert_eq!(op["type"], json!(["string", "null"]));
        assert!(
            op["description"]
                .as_str()
                .is_some_and(|text| text.contains("tasks_update"))
        );
    }

    #[test]
    fn published_rest_and_mcp_schemas_have_the_same_shape() {
        let document = document();
        let paths = document["paths"].as_object().expect("paths");
        let components = json!({"$defs": document["components"]["schemas"]});
        for info in metadata() {
            if !info.mcp {
                continue;
            }
            let (mcp_input, mcp_output) =
                xboct_log_ops::tool_schema(info.name).expect("tool schema");
            let mcp_input = schema::publish(mcp_input, Surface::Mcp);
            let mcp_output = schema::publish(mcp_output, Surface::Mcp);
            let path = &paths[&format!("/api/{}", info.name)];
            let api_input = &path["post"]["requestBody"]["content"]["application/json"]["schema"];
            let api_output =
                &path["post"]["responses"]["200"]["content"]["application/json"]["schema"];
            assert_same_shape(&mcp_input, &mcp_input, api_input, &components, info.name);
            assert_same_shape(&mcp_output, &mcp_output, api_output, &components, info.name);
        }
    }

    fn assert_same_shape(
        left: &Value,
        left_root: &Value,
        right: &Value,
        right_root: &Value,
        name: &str,
    ) {
        let left = schema::deref(left, left_root);
        let right = schema::deref(right, right_root);
        for key in ["type", "enum", "default", "required"] {
            assert_eq!(
                left.get(key),
                right.get(key),
                "{name}: {key} differs between REST and MCP"
            );
        }
        for key in ["anyOf", "oneOf"] {
            match (
                left.get(key).and_then(Value::as_array),
                right.get(key).and_then(Value::as_array),
            ) {
                (Some(left_variants), Some(right_variants)) => {
                    assert_eq!(
                        left_variants.len(),
                        right_variants.len(),
                        "{name}: {key} length differs"
                    );
                    for (index, (left_variant, right_variant)) in
                        left_variants.iter().zip(right_variants).enumerate()
                    {
                        assert_same_shape(
                            left_variant,
                            left_root,
                            right_variant,
                            right_root,
                            &format!("{name}.{key}[{index}]"),
                        );
                    }
                }
                (None, None) => {}
                _ => panic!("{name}: {key} differs between REST and MCP"),
            }
        }
        match (
            left.get("properties").and_then(Value::as_object),
            right.get("properties").and_then(Value::as_object),
        ) {
            (Some(left_props), Some(right_props)) => {
                let left_keys: BTreeSet<_> = left_props.keys().map(String::as_str).collect();
                let right_keys: BTreeSet<_> = right_props.keys().map(String::as_str).collect();
                assert_eq!(left_keys, right_keys, "{name}: property set differs");
                for key in left_keys {
                    assert_same_shape(
                        &left_props[key],
                        left_root,
                        &right_props[key],
                        right_root,
                        &format!("{name}.{key}"),
                    );
                }
            }
            (None, None) => {}
            _ => panic!("{name}: properties differ between REST and MCP"),
        }
        match (left.get("items"), right.get("items")) {
            (Some(left_items), Some(right_items)) => assert_same_shape(
                left_items,
                left_root,
                right_items,
                right_root,
                &format!("{name}.items"),
            ),
            (None, None) => {}
            _ => panic!("{name}: items differs between REST and MCP"),
        }
    }
}
