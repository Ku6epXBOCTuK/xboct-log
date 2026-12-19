use axum::{extract::FromRequestParts, http::request::Parts, response::Response};
use xboct_log_core::{AccessError, AuthError, InstanceRole};

use crate::{AppState, error_response};

use super::{
    AuthContext, AuthenticatedSession, parse_credential, store::ApiCredential,
    transport::require_same_origin,
};

pub(crate) struct SessionCaller {
    session: AuthenticatedSession,
}

impl SessionCaller {
    pub(crate) fn session(&self) -> &AuthenticatedSession {
        &self.session
    }
}

impl FromRequestParts<AppState> for SessionCaller {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let context = parts
            .extensions
            .get::<AuthContext>()
            .ok_or_else(|| error_response(&AuthError::SignInRequired.into()))?;
        let credential = match context {
            AuthContext::Local => {
                return Err(error_response(&AuthError::AuthenticationDisabled.into()));
            }
            AuthContext::Required {
                credential: Some(ApiCredential::Session(session)),
            } => session,
            AuthContext::Required {
                credential: Some(ApiCredential::MachineToken(_)),
            } => return Err(error_response(&AuthError::SessionRequired.into())),
            AuthContext::Required { credential: None } => {
                return Err(error_response(&AuthError::SignInRequired.into()));
            }
        };
        let cookie = parse_credential(&parts.headers).is_some_and(|value| value.is_cookie());
        require_same_origin(
            &parts.headers,
            state.oauth.origin.as_str(),
            cookie,
            &parts.method,
        )
        .map_err(|error| error_response(&error))?;
        Ok(Self {
            session: credential.clone(),
        })
    }
}

pub(crate) struct AdminSession;

impl FromRequestParts<AppState> for AdminSession {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let caller = SessionCaller::from_request_parts(parts, state).await?;
        if caller.session.principal().instance_role() != InstanceRole::Admin {
            return Err(error_response(&AccessError::AdministratorRequired.into()));
        }
        Ok(Self)
    }
}

pub(crate) struct AdminApi;

impl FromRequestParts<AppState> for AdminApi {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let context = parts
            .extensions
            .get::<AuthContext>()
            .ok_or_else(|| error_response(&AuthError::SignInRequired.into()))?;
        match context {
            AuthContext::Local => Ok(Self),
            AuthContext::Required {
                credential: Some(credential),
            } => {
                if credential.principal().instance_role() != InstanceRole::Admin {
                    return Err(error_response(&AccessError::AdministratorRequired.into()));
                }
                let cookie =
                    parse_credential(&parts.headers).is_some_and(|value| value.is_cookie());
                require_same_origin(
                    &parts.headers,
                    state.oauth.origin.as_str(),
                    cookie,
                    &parts.method,
                )
                .map_err(|error| error_response(&error))?;
                Ok(Self)
            }
            AuthContext::Required { credential: None } => {
                Err(error_response(&AuthError::SignInRequired.into()))
            }
        }
    }
}
