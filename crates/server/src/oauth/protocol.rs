use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use url::Url;
use xboct_log_core::{AppError, Result};
use xboct_log_core::{SourceOperation, UnexpectedError};

pub(crate) const MCP_SCOPE: &str = "mcp";
pub(crate) const ACCESS_TOKEN_PREFIX: &str = "xbl_oat_";
pub(crate) const REFRESH_TOKEN_PREFIX: &str = "xbl_ort_";
pub(crate) const CLIENT_TOKEN_PREFIX: &str = "xbl_client_";
pub(crate) const CODE_TOKEN_PREFIX: &str = "xbl_oac_";
pub(crate) const REQUEST_TOKEN_PREFIX: &str = "xbl_oar_";
pub(crate) const GRANT_TOKEN_PREFIX: &str = "xbl_og_";

pub(crate) fn validate_redirect_uri(raw: &str) -> std::result::Result<(), String> {
    if raw.len() > 2048 {
        return Err("redirect_uri is too long".to_owned());
    }
    let url = Url::parse(raw).map_err(|error| format!("redirect_uri is not a URL: {error}"))?;
    if url.fragment().is_some() {
        return Err("redirect_uri must not contain a fragment".to_owned());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("redirect_uri must not contain credentials".to_owned());
    }
    let Some(host) = url.host_str() else {
        return Err("redirect_uri must contain a host".to_owned());
    };
    match url.scheme() {
        "https" => Ok(()),
        "http" => {
            let loopback = host.eq_ignore_ascii_case("localhost")
                || host
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|address| address.is_loopback());
            if loopback {
                Ok(())
            } else {
                Err("redirect_uri must use https unless the host is loopback".to_owned())
            }
        }
        _ => Err("redirect_uri must use https or loopback http".to_owned()),
    }
}

pub(crate) fn validate_redirect_uris(values: &[String]) -> std::result::Result<(), String> {
    if values.is_empty() || values.len() > 10 {
        return Err("redirect_uris must contain 1 to 10 entries".to_owned());
    }
    for value in values {
        validate_redirect_uri(value)?;
    }
    Ok(())
}

pub(crate) fn validate_pkce_challenge(value: &str) -> std::result::Result<(), String> {
    if !(43..=128).contains(&value.len())
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(
            "code_challenge must be a base64url value from 43 to 128 characters".to_owned(),
        );
    }
    Ok(())
}

pub(crate) fn validate_code_verifier(value: &str) -> std::result::Result<(), String> {
    if !(43..=128).contains(&value.len())
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~'))
    {
        return Err("code_verifier must be 43 to 128 unreserved characters".to_owned());
    }
    Ok(())
}

pub(crate) fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

pub(crate) fn digest(value: &str) -> String {
    Sha256::digest(value.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(crate) fn random_token(prefix: &str) -> Result<String> {
    let mut buffer = [0u8; 32];
    getrandom::fill(&mut buffer).map_err(|error| {
        AppError::from(UnexpectedError::Source {
            operation: SourceOperation::Random,
            source: Box::new(error),
        })
    })?;
    let mut token = String::with_capacity(prefix.len() + buffer.len() * 2);
    token.push_str(prefix);
    for byte in buffer {
        use std::fmt::Write as _;
        let _ = write!(token, "{byte:02x}");
    }
    Ok(token)
}
