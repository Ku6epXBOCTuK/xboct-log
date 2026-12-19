use chrono::Utc;
use serde::Serialize;
use sqlx::{Row, SqliteConnection};
use xboct_log_core::{Actor, AppError, Result, UserId};
use xboct_log_core::{AuthError, SourceOperation, UnexpectedError};

use super::store::{AuthService, McpCredential};

use crate::oauth::protocol::{
    ACCESS_TOKEN_PREFIX, CLIENT_TOKEN_PREFIX, CODE_TOKEN_PREFIX, GRANT_TOKEN_PREFIX,
    REFRESH_TOKEN_PREFIX, REQUEST_TOKEN_PREFIX, digest, pkce_challenge, random_token,
    validate_code_verifier,
};

const CODE_TTL_SECS: i64 = 60;
const REQUEST_TTL_SECS: i64 = 600;
const ACCESS_TTL_SECS: i64 = 3600;
const REFRESH_TTL_SECS: i64 = 30 * 24 * 3600;

#[derive(Clone, Debug)]
pub(crate) struct StoredClient {
    pub client_id: String,
    pub client_name: String,
    pub redirect_uris: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct PendingRequest {
    pub id: String,
    pub user_id: UserId,
    pub client_id: String,
    pub client_name: String,
    pub redirect_uri: String,
    pub scope: String,
    pub resource: String,
    pub state: Option<String>,
    pub code_challenge: String,
    pub expires_at: i64,
}

#[derive(Debug)]
pub(crate) struct TokenPair {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: i64,
}

pub(crate) enum CodeExchange {
    Issued(TokenPair),
    InvalidGrant,
}

pub(crate) enum RefreshOutcome {
    Issued(TokenPair),
    InvalidGrant,
}

pub(crate) enum DecisionOutcome {
    Allowed {
        request: PendingRequest,
        code: String,
    },
    Denied {
        request: PendingRequest,
    },
}

#[derive(Clone, Debug, Serialize)]
pub struct ConnectedApp {
    pub client_id: String,
    pub client_name: String,
    pub authorizations: i64,
    pub connected_at: i64,
    pub last_used_at: i64,
}

fn now_secs() -> i64 {
    Utc::now().timestamp()
}

pub(crate) async fn insert_client(
    auth: &AuthService,
    client_name: &str,
    redirect_uris: &[String],
) -> Result<StoredClient> {
    let client_id = random_token(CLIENT_TOKEN_PREFIX)?;
    let redirects = serde_json::to_string(redirect_uris).map_err(|error| {
        AppError::from(UnexpectedError::Source {
            operation: SourceOperation::EncodeRedirectUris,
            source: Box::new(error),
        })
    })?;
    sqlx::query(
        "INSERT INTO oauth_clients (client_id, client_name, redirect_uris, created_at)
         VALUES (?, ?, ?, ?)",
    )
    .bind(&client_id)
    .bind(client_name)
    .bind(redirects)
    .bind(now_secs())
    .execute(auth.repo().db.pool())
    .await?;
    Ok(StoredClient {
        client_id,
        client_name: client_name.to_owned(),
        redirect_uris: redirect_uris.to_vec(),
    })
}

pub(crate) async fn find_client(
    auth: &AuthService,
    client_id: &str,
) -> Result<Option<StoredClient>> {
    let row: Option<(String, String, String)> = sqlx::query_as(
        "SELECT client_id, client_name, redirect_uris FROM oauth_clients WHERE client_id = ?",
    )
    .bind(client_id)
    .fetch_optional(auth.repo().db.pool())
    .await?;
    row.map(|(client_id, client_name, redirects)| {
        let redirect_uris: Vec<String> = serde_json::from_str(&redirects).map_err(|error| {
            AppError::from(UnexpectedError::Source {
                operation: SourceOperation::DecodeRedirectUris,
                source: Box::new(error),
            })
        })?;
        Ok(StoredClient {
            client_id,
            client_name,
            redirect_uris,
        })
    })
    .transpose()
}

pub(crate) struct NewRequest<'a> {
    pub user_id: &'a UserId,
    pub client: &'a StoredClient,
    pub redirect_uri: &'a str,
    pub scope: &'a str,
    pub resource: &'a str,
    pub state: Option<&'a str>,
    pub code_challenge: &'a str,
}

pub(crate) async fn insert_request(auth: &AuthService, request: NewRequest<'_>) -> Result<String> {
    let id = random_token(REQUEST_TOKEN_PREFIX)?;
    let now = now_secs();
    sqlx::query("DELETE FROM oauth_requests WHERE expires_at < ?")
        .bind(now - 24 * 3600)
        .execute(auth.repo().db.pool())
        .await?;
    sqlx::query(
        "INSERT INTO oauth_requests (
             id, user_id, client_id, client_name, redirect_uri, scope, resource,
             state, code_challenge, code_challenge_method, created_at, expires_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'S256', ?, ?)",
    )
    .bind(&id)
    .bind(request.user_id)
    .bind(&request.client.client_id)
    .bind(&request.client.client_name)
    .bind(request.redirect_uri)
    .bind(request.scope)
    .bind(request.resource)
    .bind(request.state)
    .bind(request.code_challenge)
    .bind(now)
    .bind(now + REQUEST_TTL_SECS)
    .execute(auth.repo().db.pool())
    .await?;
    Ok(id)
}

fn pending_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<PendingRequest> {
    Ok(PendingRequest {
        id: row.try_get("id")?,
        user_id: row.try_get("user_id")?,
        client_id: row.try_get("client_id")?,
        client_name: row.try_get("client_name")?,
        redirect_uri: row.try_get("redirect_uri")?,
        scope: row.try_get("scope")?,
        resource: row.try_get("resource")?,
        state: row.try_get("state")?,
        code_challenge: row.try_get("code_challenge")?,
        expires_at: row.try_get("expires_at")?,
    })
}

pub(crate) async fn pending_request(
    auth: &AuthService,
    request_id: &str,
    user_id: &UserId,
) -> Result<Option<PendingRequest>> {
    let row = sqlx::query(
        "SELECT id, user_id, client_id, client_name, redirect_uri, scope, resource,
                state, code_challenge, expires_at
         FROM oauth_requests
         WHERE id = ? AND user_id = ? AND decided_at IS NULL AND expires_at > ?",
    )
    .bind(request_id)
    .bind(user_id)
    .bind(now_secs())
    .fetch_optional(auth.repo().db.pool())
    .await?;
    row.as_ref().map(pending_from_row).transpose()
}

pub(crate) async fn decide_request(
    auth: &AuthService,
    request_id: &str,
    user_id: &UserId,
    allow: bool,
) -> Result<DecisionOutcome> {
    let now = now_secs();
    let mut tx = auth.repo().db.begin().await?;
    let row = sqlx::query(
        "SELECT id, user_id, client_id, client_name, redirect_uri, scope, resource,
                state, code_challenge, expires_at, decided_at
         FROM oauth_requests WHERE id = ? AND user_id = ?",
    )
    .bind(request_id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Err(AuthError::OAuthConsentNotFound.into());
    };
    let request = pending_from_row(&row)?;
    let decided_at: Option<i64> = row.try_get("decided_at")?;
    if decided_at.is_some() || request.expires_at <= now {
        return Err(AuthError::OAuthConsentHandled.into());
    }
    let decision = if allow { "allow" } else { "deny" };
    sqlx::query("UPDATE oauth_requests SET decided_at = ?, decision = ? WHERE id = ?")
        .bind(now)
        .bind(decision)
        .bind(&request.id)
        .execute(&mut *tx)
        .await?;
    if !allow {
        tx.commit().await?;
        return Ok(DecisionOutcome::Denied { request });
    }
    let code = random_token(CODE_TOKEN_PREFIX)?;
    sqlx::query(
        "INSERT INTO oauth_codes (
             code_hash, user_id, client_id, client_name, redirect_uri, scope, resource,
             code_challenge, expires_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(digest(&code))
    .bind(&request.user_id)
    .bind(&request.client_id)
    .bind(&request.client_name)
    .bind(&request.redirect_uri)
    .bind(&request.scope)
    .bind(&request.resource)
    .bind(&request.code_challenge)
    .bind(now + CODE_TTL_SECS)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(DecisionOutcome::Allowed { request, code })
}

async fn revoke_grant(conn: &mut SqliteConnection, grant_id: &str, now: i64) -> Result<()> {
    sqlx::query("UPDATE oauth_grants SET revoked_at = ? WHERE id = ? AND revoked_at IS NULL")
        .bind(now)
        .bind(grant_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("UPDATE oauth_tokens SET revoked_at = ? WHERE grant_id = ? AND revoked_at IS NULL")
        .bind(now)
        .bind(grant_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn issue_tokens(
    conn: &mut SqliteConnection,
    grant_id: &str,
    user_id: &UserId,
    client_id: &str,
    scope: &str,
    resource: &str,
    now: i64,
) -> Result<TokenPair> {
    let access_token = random_token(ACCESS_TOKEN_PREFIX)?;
    let refresh_token = random_token(REFRESH_TOKEN_PREFIX)?;
    for (token, kind, ttl) in [
        (&access_token, "access", ACCESS_TTL_SECS),
        (&refresh_token, "refresh", REFRESH_TTL_SECS),
    ] {
        sqlx::query(
            "INSERT INTO oauth_tokens (
                 token_hash, grant_id, user_id, client_id, kind, scope, resource,
                 created_at, expires_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(digest(token))
        .bind(grant_id)
        .bind(user_id)
        .bind(client_id)
        .bind(kind)
        .bind(scope)
        .bind(resource)
        .bind(now)
        .bind(now + ttl)
        .execute(&mut *conn)
        .await?;
    }
    Ok(TokenPair {
        access_token,
        refresh_token,
        expires_in: ACCESS_TTL_SECS,
    })
}

pub(crate) async fn exchange_code(
    auth: &AuthService,
    code: &str,
    client_id: &str,
    redirect_uri: &str,
    code_verifier: &str,
    resource: &str,
) -> Result<CodeExchange> {
    if validate_code_verifier(code_verifier).is_err() {
        return Ok(CodeExchange::InvalidGrant);
    }
    let now = now_secs();
    let mut tx = auth.repo().db.begin().await?;
    let row = sqlx::query(
        "SELECT user_id, client_id, client_name, redirect_uri, scope, resource, code_challenge,
                expires_at, consumed_at, grant_id
         FROM oauth_codes WHERE code_hash = ?",
    )
    .bind(digest(code))
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Ok(CodeExchange::InvalidGrant);
    };
    let user_id: UserId = row.try_get("user_id")?;
    let stored_client_id: String = row.try_get("client_id")?;
    let client_name: String = row.try_get("client_name")?;
    let stored_redirect: String = row.try_get("redirect_uri")?;
    let scope: String = row.try_get("scope")?;
    let stored_resource: String = row.try_get("resource")?;
    let challenge: String = row.try_get("code_challenge")?;
    let expires_at: i64 = row.try_get("expires_at")?;
    let consumed_at: Option<i64> = row.try_get("consumed_at")?;
    let grant_id: Option<String> = row.try_get("grant_id")?;
    if consumed_at.is_some() {
        if let Some(grant_id) = &grant_id {
            revoke_grant(&mut tx, grant_id, now).await?;
        }
        tx.commit().await?;
        return Ok(CodeExchange::InvalidGrant);
    }
    if expires_at <= now
        || stored_client_id != client_id
        || stored_redirect != redirect_uri
        || stored_resource != resource
        || pkce_challenge(code_verifier) != challenge
    {
        return Ok(CodeExchange::InvalidGrant);
    }
    let new_grant_id = random_token(GRANT_TOKEN_PREFIX)?;
    sqlx::query(
        "INSERT INTO oauth_grants (
             id, user_id, client_id, client_name, scope, resource, created_at, last_used_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&new_grant_id)
    .bind(&user_id)
    .bind(&stored_client_id)
    .bind(&client_name)
    .bind(&scope)
    .bind(&stored_resource)
    .bind(now)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    let consumed = sqlx::query(
        "UPDATE oauth_codes SET consumed_at = ?, grant_id = ? WHERE code_hash = ? AND consumed_at IS NULL",
    )
    .bind(now)
    .bind(&new_grant_id)
    .bind(digest(code))
    .execute(&mut *tx)
    .await?;
    if consumed.rows_affected() != 1 {
        revoke_grant(&mut tx, &new_grant_id, now).await?;
        tx.commit().await?;
        return Ok(CodeExchange::InvalidGrant);
    }
    let pair = issue_tokens(
        &mut tx,
        &new_grant_id,
        &user_id,
        &stored_client_id,
        &scope,
        &stored_resource,
        now,
    )
    .await?;
    tx.commit().await?;
    Ok(CodeExchange::Issued(pair))
}

pub(crate) async fn refresh_tokens(
    auth: &AuthService,
    refresh_token: &str,
    client_id: &str,
    resource: &str,
) -> Result<RefreshOutcome> {
    let now = now_secs();
    let mut tx = auth.repo().db.begin().await?;
    let row = sqlx::query(
        "SELECT grant_id, user_id, client_id, scope, resource, expires_at,
                revoked_at, rotated_at
         FROM oauth_tokens WHERE token_hash = ? AND kind = 'refresh'",
    )
    .bind(digest(refresh_token))
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Ok(RefreshOutcome::InvalidGrant);
    };
    let grant_id: String = row.try_get("grant_id")?;
    let user_id: UserId = row.try_get("user_id")?;
    let stored_client_id: String = row.try_get("client_id")?;
    let scope: String = row.try_get("scope")?;
    let stored_resource: String = row.try_get("resource")?;
    let expires_at: i64 = row.try_get("expires_at")?;
    let revoked_at: Option<i64> = row.try_get("revoked_at")?;
    let rotated_at: Option<i64> = row.try_get("rotated_at")?;
    if rotated_at.is_some() {
        revoke_grant(&mut tx, &grant_id, now).await?;
        tx.commit().await?;
        return Ok(RefreshOutcome::InvalidGrant);
    }
    let grant_revoked: Option<i64> =
        sqlx::query_scalar("SELECT revoked_at FROM oauth_grants WHERE id = ?")
            .bind(&grant_id)
            .fetch_optional(&mut *tx)
            .await?
            .flatten();
    if revoked_at.is_some()
        || grant_revoked.is_some()
        || expires_at <= now
        || stored_client_id != client_id
        || stored_resource != resource
    {
        return Ok(RefreshOutcome::InvalidGrant);
    }
    let rotated = sqlx::query(
        "UPDATE oauth_tokens SET rotated_at = ? WHERE token_hash = ? AND rotated_at IS NULL",
    )
    .bind(now)
    .bind(digest(refresh_token))
    .execute(&mut *tx)
    .await?;
    if rotated.rows_affected() != 1 {
        revoke_grant(&mut tx, &grant_id, now).await?;
        tx.commit().await?;
        return Ok(RefreshOutcome::InvalidGrant);
    }
    sqlx::query("UPDATE oauth_grants SET last_used_at = ? WHERE id = ?")
        .bind(now)
        .bind(&grant_id)
        .execute(&mut *tx)
        .await?;
    let pair = issue_tokens(
        &mut tx,
        &grant_id,
        &user_id,
        &stored_client_id,
        &scope,
        &stored_resource,
        now,
    )
    .await?;
    tx.commit().await?;
    Ok(RefreshOutcome::Issued(pair))
}

pub(crate) async fn revoke_token(auth: &AuthService, token: &str, client_id: &str) -> Result<()> {
    let now = now_secs();
    let mut tx = auth.repo().db.begin().await?;
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT grant_id, kind FROM oauth_tokens WHERE token_hash = ? AND client_id = ?",
    )
    .bind(digest(token))
    .bind(client_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((grant_id, kind)) = row else {
        return Ok(());
    };
    if kind == "refresh" {
        revoke_grant(&mut tx, &grant_id, now).await?;
    } else {
        sqlx::query(
            "UPDATE oauth_tokens SET revoked_at = ? WHERE token_hash = ? AND revoked_at IS NULL",
        )
        .bind(now)
        .bind(digest(token))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub(crate) async fn revoke_all_for_user(
    conn: &mut SqliteConnection,
    user_id: &UserId,
    now: i64,
) -> Result<()> {
    sqlx::query("UPDATE oauth_grants SET revoked_at = ? WHERE user_id = ? AND revoked_at IS NULL")
        .bind(now)
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM oauth_tokens WHERE user_id = ?")
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM oauth_codes WHERE user_id = ?")
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM oauth_requests WHERE user_id = ?")
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub(crate) async fn list_connected_apps(
    auth: &AuthService,
    user_id: &UserId,
) -> Result<Vec<ConnectedApp>> {
    let rows = sqlx::query(
        "SELECT g.client_id, g.client_name, COUNT(DISTINCT g.id) AS authorizations,
                MIN(g.created_at) AS connected_at, MAX(g.last_used_at) AS last_used_at
         FROM oauth_grants g
         WHERE g.user_id = ? AND g.revoked_at IS NULL
           AND EXISTS (
               SELECT 1 FROM oauth_tokens t
               WHERE t.grant_id = g.id AND t.revoked_at IS NULL AND t.expires_at > ?
           )
         GROUP BY g.client_id, g.client_name
         ORDER BY MAX(g.last_used_at) DESC, g.client_name COLLATE NOCASE",
    )
    .bind(user_id)
    .bind(now_secs())
    .fetch_all(auth.repo().db.pool())
    .await?;
    rows.iter()
        .map(|row| {
            Ok(ConnectedApp {
                client_id: row.try_get("client_id")?,
                client_name: row.try_get("client_name")?,
                authorizations: row.try_get("authorizations")?,
                connected_at: row.try_get("connected_at")?,
                last_used_at: row.try_get("last_used_at")?,
            })
        })
        .collect()
}

pub(crate) async fn revoke_user_app_by_id(
    auth: &AuthService,
    user_id: &UserId,
    client_id: &str,
) -> Result<()> {
    revoke_client_grants(auth, user_id, client_id).await
}

async fn revoke_client_grants(auth: &AuthService, user_id: &UserId, client_id: &str) -> Result<()> {
    let now = now_secs();
    let mut tx = auth.repo().db.begin().await?;
    let grants: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM oauth_grants
         WHERE user_id = ? AND client_id = ? AND revoked_at IS NULL",
    )
    .bind(user_id)
    .bind(client_id)
    .fetch_all(&mut *tx)
    .await?;
    for grant_id in grants {
        revoke_grant(&mut tx, &grant_id, now).await?;
    }
    tx.commit().await?;
    Ok(())
}

pub(crate) async fn resolve_access_token(
    auth: &AuthService,
    token: &str,
    resource: &str,
) -> Result<Option<McpCredential>> {
    let now = now_secs();
    let row: Option<(UserId,)> = sqlx::query_as(
        "SELECT t.user_id
         FROM oauth_tokens t
         JOIN oauth_grants g ON g.id = t.grant_id
         WHERE t.token_hash = ? AND t.kind = 'access'
           AND t.revoked_at IS NULL AND t.expires_at > ?
           AND g.revoked_at IS NULL
           AND t.scope = 'mcp' AND t.resource = ?",
    )
    .bind(digest(token))
    .bind(now)
    .bind(resource)
    .fetch_optional(auth.repo().db.pool())
    .await?;
    let Some((user_id,)) = row else {
        return Ok(None);
    };
    let actor: Option<(UserId, String)> =
        sqlx::query_as("SELECT id, username FROM users WHERE id = ?")
            .bind(&user_id)
            .fetch_optional(auth.repo().db.pool())
            .await?;
    let Some((id, username)) = actor else {
        return Ok(None);
    };
    let principal = match auth.principal_for_actor(Actor::new(id, username)).await {
        Ok(principal) => principal,
        Err(error) if error.kind() == xboct_log_core::AppErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(Some(McpCredential::OAuth { principal }))
}
