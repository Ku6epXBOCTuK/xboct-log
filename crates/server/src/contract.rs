use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::Serialize;
use xboct_log_core::{AppErrorKind, ConflictReason};

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    pub ok: bool,
    pub app: &'static str,
    pub version: &'static str,
    pub instance_id: String,
}

#[derive(Serialize, JsonSchema)]
pub struct Session {
    pub username: String,
    pub role: xboct_log_core::InstanceRole,
}

#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
pub enum SessionSlot {
    SignedIn(Session),
    SignedOut,
}

#[derive(Serialize, JsonSchema)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum AuthState {
    Local,
    Required { session: SessionSlot },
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

fn conflict_reason_schema(generator: &mut SchemaGenerator) -> Schema {
    generator.subschema_for::<ConflictReason>()
}
