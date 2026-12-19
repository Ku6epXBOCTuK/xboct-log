use axum::http::{HeaderMap, Method, header};
use xboct_log_core::AuthError;

use xboct_log_core::{Access, AppError, Principal, Result};

use super::AuthMode;
use super::store::ApiCredential;

pub const TOKEN_HEADER: &str = "x-xboct-token";
pub const COOKIE_NAME: &str = "xboct_session";

#[derive(Clone)]
pub(crate) enum Credential {
    TokenHeader(String),
    Bearer(String),
    CookieSession(String),
}

impl Credential {
    pub(crate) fn is_cookie(&self) -> bool {
        matches!(self, Self::CookieSession(_))
    }
}

impl std::fmt::Debug for Credential {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TokenHeader(_) => formatter.write_str("TokenHeader([redacted])"),
            Self::Bearer(_) => formatter.write_str("Bearer([redacted])"),
            Self::CookieSession(_) => formatter.write_str("CookieSession([redacted])"),
        }
    }
}

pub(crate) fn require_same_origin(
    headers: &HeaderMap,
    origin: &str,
    cookie: bool,
    method: &Method,
) -> Result<()> {
    let unsafe_cookie = cookie && !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS);
    match headers.get(header::ORIGIN) {
        Some(value) => {
            let value = value
                .to_str()
                .map_err(|_| AppError::from(AuthError::InvalidOriginHeader))?;
            if !value.eq_ignore_ascii_case(origin) {
                return Err(AuthError::CrossOriginNotAllowed.into());
            }
        }
        None if unsafe_cookie => return Err(AuthError::CrossOriginNotAllowed.into()),
        None => {}
    }
    Ok(())
}

pub(crate) fn parse_credential(headers: &HeaderMap) -> Option<Credential> {
    if let Some(value) = headers
        .get(TOKEN_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Some(Credential::TokenHeader(value.to_owned()));
    }
    if let Some(value) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(bearer_token)
    {
        return Some(Credential::Bearer(value.to_owned()));
    }
    cookie_token(headers).map(Credential::CookieSession)
}

pub(crate) fn bearer_token(value: &str) -> Option<&str> {
    let mut parts = value.split_whitespace();
    let scheme = parts.next()?;
    let token = parts.next()?;
    (scheme.eq_ignore_ascii_case("Bearer") && parts.next().is_none()).then_some(token)
}

fn cookie_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|cookies| {
            cookies.split(';').find_map(|cookie| {
                let (name, value) = cookie.trim().split_once('=')?;
                (name == COOKIE_NAME && !value.is_empty()).then(|| value.to_owned())
            })
        })
}

#[derive(Clone)]
pub(crate) enum AuthContext {
    Local,
    Required { credential: Option<ApiCredential> },
}

impl AuthContext {
    pub(crate) fn mode(&self) -> AuthMode {
        match self {
            Self::Local => AuthMode::Local,
            Self::Required { .. } => AuthMode::Required,
        }
    }

    pub(crate) fn principal(&self) -> Option<&Principal> {
        match self {
            Self::Local => None,
            Self::Required { credential } => credential.as_ref().map(ApiCredential::principal),
        }
    }

    pub(crate) fn access(&self) -> Result<Access> {
        match self {
            Self::Local => Ok(Access::local()),
            Self::Required {
                credential: Some(credential),
            } => Ok(Access::user(credential.principal().clone())),
            Self::Required { credential: None } => Err(AuthError::SignInRequired.into()),
        }
    }
}
