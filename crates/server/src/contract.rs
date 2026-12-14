use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::Serialize;
use xboct_log_core::{AppErrorKind, ConflictReason};

use crate::auth::AuthMode;

#[derive(Serialize, JsonSchema)]
pub struct AuthState {
    #[schemars(schema_with = "auth_mode_schema")]
    pub mode: AuthMode,
    pub authenticated: bool,
    pub username: Option<String>,
}

#[derive(serde::Deserialize, JsonSchema)]
pub struct LoginInput {
    pub username: String,
    #[schemars(extend("format" = "password"))]
    pub password: String,
}

#[derive(Serialize, JsonSchema)]
pub struct LoginOutput {
    pub ok: bool,
    pub username: String,
    pub token: String,
}

#[derive(Serialize, JsonSchema)]
pub struct LogoutOutput {
    pub ok: bool,
}

#[derive(Serialize, JsonSchema)]
#[schemars(extend("title" = serde_json::Value::Null))]
pub struct ErrorBody {
    #[schemars(with = "String")]
    pub kind: AppErrorKind,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default, schema_with = "conflict_reason_schema")]
    pub reason: Option<ConflictReason>,
}

fn auth_mode_schema(generator: &mut SchemaGenerator) -> Schema {
    <AuthMode as JsonSchema>::json_schema(generator)
}

fn conflict_reason_schema(generator: &mut SchemaGenerator) -> Schema {
    generator.subschema_for::<ConflictReason>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn error_schema_keeps_the_published_shape() {
        let schema = schemars::schema_for!(ErrorBody);
        let value = serde_json::to_value(schema).unwrap();
        assert_eq!(value["properties"]["kind"]["type"], json!("string"));
        assert_eq!(
            value["properties"]["reason"]["$ref"],
            json!("#/$defs/ConflictReason")
        );
        assert_eq!(value["required"], json!(["kind", "message"]));
    }

    #[test]
    fn auth_state_inlines_the_mode_enum() {
        let schema = schemars::schema_for!(AuthState);
        let value = serde_json::to_value(schema).unwrap();
        assert_eq!(
            value["properties"]["mode"]["enum"],
            json!(["local", "required"])
        );
        assert_eq!(value["required"], json!(["mode", "authenticated"]));
    }

    #[test]
    fn login_input_marks_the_password() {
        let schema = schemars::schema_for!(LoginInput);
        let value = serde_json::to_value(schema).unwrap();
        assert_eq!(value["properties"]["password"]["format"], json!("password"));
    }
}
