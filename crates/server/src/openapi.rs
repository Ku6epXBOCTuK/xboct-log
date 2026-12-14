use serde_json::{Map, Value, json};
use xboct_log_core::{ConflictReason, contract_constants};
use xboct_log_ops::schema::{self, Surface};
use xboct_log_ops::{Kind, metadata, operation_schema};

pub fn document() -> Value {
    let mut paths = Map::new();
    let mut defs = Map::new();
    let mut operations = Map::new();
    for info in metadata() {
        let Some((_, input, output)) = operation_schema(info.name) else {
            continue;
        };
        let path = if info.webhook {
            "/api/hook".to_owned()
        } else {
            format!("/api/{}", info.name)
        };
        paths.insert(
            path.clone(),
            json!({
                "post": {
                    "operationId": info.name,
                    "summary": info.doc.summary,
                    "description": info.doc.body,
                    "requestBody": {
                        "required": true,
                        "content": {"application/json": {"schema": schema::publish(input, Surface::OpenApi { defs: &mut defs })}},
                    },
                    "responses": {
                        "200": {
                            "description": "The result of the operation",
                            "content": {"application/json": {"schema": schema::publish(output, Surface::OpenApi { defs: &mut defs })}},
                        },
                        "400": error_response("The input is not valid"),
                        "401": error_response("Sign in is required"),
                        "404": error_response("The thing does not exist"),
                        "409": error_response("The change clashes with the current state"),
                        "500": error_response("The operation failed"),
                    },
                }
            }),
        );
        let name = path.strip_prefix("/api/").expect("operation path");
        let kind = if info.kind == Kind::Query {
            "query"
        } else {
            "command"
        };
        operations.insert(name.to_owned(), json!(kind));
    }

    paths.insert(
        "/api/auth/state".to_owned(),
        json!({
            "get": {
                "operationId": "auth_state",
                "summary": "Report whether authentication is required and if the caller is signed in",
                "security": [],
                "responses": {
                    "200": {
                        "description": "The current authentication state",
                        "content": {"application/json": {"schema": {
                            "type": "object",
                            "properties": {
                                "mode": {"type": "string", "enum": ["local", "required"]},
                                "authenticated": {"type": "boolean"},
                                "username": {"type": ["string", "null"]},
                            },
                            "required": ["mode", "authenticated"],
                        }}},
                    }
                }
            }
        }),
    );
    paths.insert(
        "/api/auth/login".to_owned(),
        json!({
            "post": {
                "operationId": "auth_login",
                "summary": "Exchange a username and password for a session",
                "security": [],
                "requestBody": {
                    "required": true,
                    "content": {"application/json": {"schema": {
                        "type": "object",
                        "properties": {
                            "username": {"type": "string"},
                            "password": {"type": "string", "format": "password"},
                        },
                        "required": ["username", "password"],
                    }}},
                },
                "responses": {
                    "200": {
                        "description": "The session cookie is set; the token is also returned for MCP clients",
                        "content": {"application/json": {"schema": {
                            "type": "object",
                            "properties": {
                                "ok": {"type": "boolean"},
                                "username": {"type": "string"},
                                "token": {"type": "string"},
                            },
                            "required": ["ok", "username", "token"],
                        }}},
                    },
                    "401": error_response("The credentials are not valid"),
                    "404": error_response("Authentication is disabled"),
                    "429": error_response("Too many sign-in attempts"),
                }
            }
        }),
    );
    paths.insert(
        "/api/auth/logout".to_owned(),
        json!({
            "post": {
                "operationId": "auth_logout",
                "summary": "Revoke the current session and clear the cookie",
                "security": [],
                "responses": {
                    "200": {
                        "description": "The session is revoked",
                        "content": {"application/json": {"schema": {
                            "type": "object",
                            "properties": {"ok": {"type": "boolean"}},
                            "required": ["ok"],
                        }}},
                    }
                }
            }
        }),
    );

    let mut schemas = Map::new();
    schemas.insert(
        "Error".to_string(),
        json!({
            "type": "object",
            "properties": {
                "kind": {"type": "string"},
                "message": {"type": "string"},
                "reason": {"$ref": "#/components/schemas/ConflictReason"},
            },
            "required": ["kind", "message"],
        }),
    );
    schemas.insert(
        "ConflictReason".to_string(),
        json!({
            "type": "string",
            "enum": ConflictReason::ALL.map(|reason| reason.as_str()),
        }),
    );
    for (name, schema) in defs {
        schemas.entry(name).or_insert(schema);
    }

    let document = json!({
        "openapi": "3.1.0",
        "info": {
            "title": "xboct-log",
            "version": env!("CARGO_PKG_VERSION"),
        },
        "x-xboct-constants": json!(contract_constants()),
        "x-xboct-operations": Value::Object(operations),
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
                    "description": "The token from POST /api/auth/login, also accepted in x-xboct-token",
                },
            },
            "schemas": Value::Object(schemas),
        },
    });
    document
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
        assert_eq!(paths.len(), metadata().len() + 3);
        for info in metadata() {
            let path = &paths[&format!("/api/{}", info.name)];
            let post = &path["post"];
            assert_eq!(post["operationId"], info.name);
            let kind = if info.kind == Kind::Query {
                "query"
            } else {
                "command"
            };
            assert_eq!(document["x-xboct-operations"][info.name], json!(kind));
            assert!(
                post["x-xboct-kind"].is_null(),
                "{} keeps x-xboct-kind",
                info.name
            );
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
        assert_eq!(
            document["paths"]["/api/auth/state"]["get"]["operationId"],
            "auth_state"
        );
        for (path, method) in [
            ("/api/auth/state", "get"),
            ("/api/auth/login", "post"),
            ("/api/auth/logout", "post"),
        ] {
            assert!(
                document["paths"][path][method]["x-xboct-kind"].is_null(),
                "{path} keeps x-xboct-kind"
            );
            assert!(
                document["x-xboct-operations"][path.strip_prefix("/api/").unwrap()].is_null(),
                "{path} is listed as an operation"
            );
        }
        assert_eq!(
            document["paths"]["/api/tasks_list"]["post"]["responses"]["401"]["description"],
            "Sign in is required"
        );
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
            _ => panic!("{name}: items differ between REST and MCP"),
        }
    }
}
