use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};
use xboct_log_core::{AppErrorKind, ConflictReason, InstanceRole, ProjectId, ProjectRole};

use crate::auth::SessionId;

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    pub ok: bool,
    pub app: &'static str,
    pub version: &'static str,
    pub instance_id: String,
}

#[derive(serde::Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RepoKeysInput {
    pub values: Vec<String>,
}

#[derive(Serialize, JsonSchema)]
pub struct RepoKeysOutput {
    pub keys: Vec<Option<String>>,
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
    Local {
        origin: String,
    },
    Required {
        origin: String,
        session: SessionSlot,
    },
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

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateAccountInput {
    pub username: String,
    #[schemars(extend("format" = "password"))]
    pub password: String,
    pub role: InstanceRole,
}

#[derive(Deserialize, JsonSchema)]
pub struct AccountPasswordResetInput {
    #[schemars(extend("format" = "password"))]
    pub password: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangePasswordInput {
    #[schemars(extend("format" = "password"))]
    pub current_password: String,
    #[schemars(extend("format" = "password"))]
    pub new_password: String,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGrantView {
    pub project_id: ProjectId,
    pub role: ProjectRole,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub username: String,
    pub role: InstanceRole,
    pub projects: Vec<ProjectGrantView>,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountList {
    pub accounts: Vec<AccountView>,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub id: SessionId,
    pub created_at: i64,
    pub expires_at: i64,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UserTokenView {
    pub id: String,
    pub name: String,
    pub created_at: i64,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountDetailsView {
    pub username: String,
    pub role: InstanceRole,
    pub projects: Vec<ProjectGrantView>,
    pub sessions: Vec<SessionView>,
    pub tokens: Vec<UserTokenView>,
    pub apps: Vec<OAuthConnectedApp>,
}

#[derive(Serialize, JsonSchema)]
pub struct AccountOperationResult {
    pub ok: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OAuthConsentInput {
    pub request_id: String,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OAuthConsent {
    pub request_id: String,
    pub client_name: String,
    pub redirect_host: String,
    pub scope: String,
    pub resource: String,
    pub expires_at: i64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OAuthConsentDecisionInput {
    pub request_id: String,
    pub allow: bool,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OAuthConsentResult {
    pub redirect_to: String,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OAuthConnectedApp {
    pub client_id: String,
    pub client_name: String,
    pub authorizations: i64,
    pub connected_at: i64,
    pub last_used_at: i64,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OAuthGrants {
    pub apps: Vec<OAuthConnectedApp>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OAuthGrantRevokeInput {
    pub client_id: String,
}

#[derive(Serialize, JsonSchema)]
pub struct OAuthRevokeGrantResult {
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
