mod extract;
mod password;
mod repository;
mod runtime;
mod store;
mod transport;
mod username;

pub(crate) mod accounts;
pub(crate) mod oauth;

#[cfg(test)]
mod tests;

use std::{fmt, net::IpAddr};

use chrono::Utc;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use xboct_log_core::{ActivitySource, Actor, MissingEntity, RequestMeta, Result};

pub(crate) use extract::{AdminApi, AdminSession, SessionCaller};
pub use password::Password;
pub(crate) use password::validate_password;
pub use runtime::AuthRuntime;
#[cfg(test)]
pub(crate) use store::ApiCredential;
pub use store::{AuthService, AuthenticatedSession};
#[cfg(test)]
pub(crate) use transport::Credential;
pub(crate) use transport::{AuthContext, bearer_token, parse_credential};
pub use transport::{COOKIE_NAME, TOKEN_HEADER};
pub use username::Username;

const TOKEN_BYTES: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RevocationPlan {
    Everything,
    ExceptSession(SessionId),
    Sessions,
    TokensAndOauth,
}

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct SessionId(String);

impl SessionId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn generate() -> Result<Self> {
        Ok(Self(random_hex(TOKEN_BYTES)?))
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl MissingEntity for SessionId {
    const ENTITY: &'static str = "session";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SessionSummary {
    pub id: SessionId,
    pub created_at: i64,
    pub expires_at: i64,
}

pub struct IssuedSession {
    pub session: SessionSummary,
    pub token: String,
}

impl fmt::Debug for IssuedSession {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("IssuedSession")
            .field("session", &self.session)
            .field("token", &"[redacted]")
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AuthMode {
    Local,
    Required,
}

impl AuthMode {
    pub fn from_has_users(has_users: bool) -> Self {
        if has_users {
            Self::Required
        } else {
            Self::Local
        }
    }
}

#[derive(Clone)]
pub(crate) struct LoginAttempt {
    pub(crate) source: IpAddr,
    pub(crate) username: String,
    pub(crate) password: Password,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AuthOutcome {
    Authenticated(Actor),
    Rejected,
    Throttled { retry_after_secs: i64 },
}

pub(crate) fn request_meta(
    source: ActivitySource,
    client: Option<String>,
    actor: Option<Actor>,
    instance_id: &str,
) -> RequestMeta {
    RequestMeta {
        source,
        client,
        actor,
        instance_id: instance_id.to_owned(),
    }
}

pub(crate) fn hex_digest(value: &[u8]) -> String {
    Sha256::digest(value)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(crate) use xboct_log_core::common::random::random_hex;

pub(crate) fn now_secs() -> i64 {
    Utc::now().timestamp()
}
