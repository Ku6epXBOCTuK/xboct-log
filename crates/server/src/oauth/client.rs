use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    sync::Mutex,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use reqwest::{Client, header};
use serde::Deserialize;
use url::Url;

use super::protocol::validate_redirect_uris;

const MAX_METADATA_BYTES: usize = 64 * 1024;
const METADATA_TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_CACHE_SECS: u64 = 300;
const MAX_CACHE_ENTRIES: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientMetadata {
    pub client_id: String,
    pub client_name: String,
    pub redirect_uris: Vec<String>,
}

#[async_trait]
pub trait ClientMetadataResolver: Send + Sync {
    async fn resolve(&self, client_id_url: &str) -> Result<ClientMetadata, String>;
}

#[derive(Deserialize)]
struct ClientMetadataDocument {
    client_id: String,
    #[serde(default)]
    client_name: Option<String>,
    redirect_uris: Vec<String>,
    #[serde(default)]
    token_endpoint_auth_method: Option<String>,
    #[serde(default)]
    grant_types: Option<Vec<String>>,
    #[serde(default)]
    response_types: Option<Vec<String>>,
}

fn validate_client_metadata_document(
    document: ClientMetadataDocument,
    expected_client_id: &str,
) -> Result<ClientMetadata, String> {
    if document.client_id != expected_client_id {
        return Err("client metadata client_id does not match the requested URL".to_owned());
    }
    let client_name = match document.client_name {
        Some(name) if !name.trim().is_empty() && name.chars().count() <= 128 => {
            name.trim().to_owned()
        }
        Some(_) => return Err("client_name must be 1 to 128 characters".to_owned()),
        None => Url::parse(expected_client_id)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| "MCP client".to_owned()),
    };
    validate_redirect_uris(&document.redirect_uris)?;
    if let Some(method) = document.token_endpoint_auth_method
        && method != "none"
    {
        return Err(
            "only public clients with token_endpoint_auth_method=none are supported".to_owned(),
        );
    }
    if let Some(grant_types) = document.grant_types
        && (grant_types.is_empty()
            || grant_types
                .iter()
                .any(|kind| kind != "authorization_code" && kind != "refresh_token")
            || !grant_types.iter().any(|kind| kind == "authorization_code"))
    {
        return Err("client metadata grant_types must include authorization_code only".to_owned());
    }
    if let Some(response_types) = document.response_types
        && (response_types.len() != 1 || response_types[0] != "code")
    {
        return Err("client metadata response_types must be [code]".to_owned());
    }
    Ok(ClientMetadata {
        client_id: document.client_id,
        client_name,
        redirect_uris: document.redirect_uris,
    })
}

pub fn parse_client_metadata(
    body: &[u8],
    expected_client_id: &str,
) -> Result<ClientMetadata, String> {
    let document: ClientMetadataDocument = serde_json::from_slice(body)
        .map_err(|error| format!("client metadata is not valid json: {error}"))?;
    validate_client_metadata_document(document, expected_client_id)
}

pub struct ReqwestClientMetadataResolver {
    cache: Mutex<HashMap<String, (Instant, ClientMetadata)>>,
}

impl ReqwestClientMetadataResolver {
    pub fn new() -> Self {
        Self {
            cache: Mutex::new(HashMap::new()),
        }
    }

    fn cached(&self, client_id: &str) -> Option<ClientMetadata> {
        let cache = self.cache.lock().ok()?;
        cache
            .get(client_id)
            .filter(|(expires_at, _)| *expires_at > Instant::now())
            .map(|(_, metadata)| metadata.clone())
    }

    fn store(&self, client_id: &str, metadata: ClientMetadata, ttl_secs: u64) {
        let Ok(mut cache) = self.cache.lock() else {
            return;
        };
        if cache.len() >= MAX_CACHE_ENTRIES {
            let now = Instant::now();
            cache.retain(|_, (expires_at, _)| *expires_at > now);
            if cache.len() >= MAX_CACHE_ENTRIES {
                cache.clear();
            }
        }
        let ttl = ttl_secs.clamp(60, 3600);
        cache.insert(
            client_id.to_owned(),
            (Instant::now() + Duration::from_secs(ttl), metadata),
        );
    }
}

impl Default for ReqwestClientMetadataResolver {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ClientMetadataResolver for ReqwestClientMetadataResolver {
    async fn resolve(&self, client_id_url: &str) -> Result<ClientMetadata, String> {
        if let Some(cached) = self.cached(client_id_url) {
            return Ok(cached);
        }
        let url = Url::parse(client_id_url)
            .map_err(|error| format!("client_id is not a URL: {error}"))?;
        if url.scheme() != "https" {
            return Err("client_id metadata URL must use https".to_owned());
        }
        if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
            return Err(
                "client_id metadata URL must not contain credentials or a fragment".to_owned(),
            );
        }
        let host = url
            .host_str()
            .ok_or_else(|| "client_id metadata URL must contain a host".to_owned())?
            .to_owned();
        let port = url.port_or_known_default().unwrap_or(443);
        let addresses: Vec<_> = tokio::net::lookup_host((host.as_str(), port))
            .await
            .map_err(|error| format!("cannot resolve client metadata host: {error}"))?
            .collect();
        if addresses.is_empty() {
            return Err("client metadata host resolved to no addresses".to_owned());
        }
        if let Some(blocked) = addresses.iter().find(|address| !is_global_ip(address.ip())) {
            return Err(format!(
                "client metadata host resolves to a non-public address: {}",
                blocked.ip()
            ));
        }
        let target = addresses[0];
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(METADATA_TIMEOUT)
            .connect_timeout(METADATA_TIMEOUT)
            .resolve(&host, target)
            .build()
            .map_err(|error| format!("cannot build client metadata http client: {error}"))?;
        let mut response = client
            .get(url.clone())
            .header(header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|error| format!("cannot fetch client metadata: {error}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "client metadata endpoint returned {}",
                response.status()
            ));
        }
        if response
            .content_length()
            .is_some_and(|length| length as usize > MAX_METADATA_BYTES)
        {
            return Err("client metadata document is too large".to_owned());
        }
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| format!("cannot read client metadata: {error}"))?
        {
            if body.len() + chunk.len() > MAX_METADATA_BYTES {
                return Err("client metadata document is too large".to_owned());
            }
            body.extend_from_slice(&chunk);
        }
        let metadata = parse_client_metadata(&body, client_id_url)?;
        let ttl = response
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok())
            .and_then(cache_max_age)
            .unwrap_or(DEFAULT_CACHE_SECS);
        self.store(client_id_url, metadata.clone(), ttl);
        Ok(metadata)
    }
}

fn cache_max_age(value: &str) -> Option<u64> {
    value.split(',').find_map(|part| {
        let part = part.trim();
        let (name, value) = part.split_once('=')?;
        name.eq_ignore_ascii_case("max-age")
            .then(|| value.trim().parse::<u64>().ok())
            .flatten()
    })
}

pub fn is_global_ip(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_global_v4(address),
        IpAddr::V6(address) => is_global_v6(address),
    }
}

fn is_global_v4(address: Ipv4Addr) -> bool {
    let [a, b, c, _] = address.octets();
    !(a == 0
        || a == 10
        || a == 127
        || (a == 100 && (64..128).contains(&b))
        || (a == 169 && b == 254)
        || (a == 172 && (16..32).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 192 && b == 0 && c == 2)
        || (a == 192 && b == 168)
        || (a == 198 && (b == 18 || b == 19))
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113)
        || a >= 224)
}

fn is_global_v6(address: Ipv6Addr) -> bool {
    let segments = address.segments();
    if address
        .to_ipv4_mapped()
        .is_some_and(|mapped| !is_global_v4(mapped))
    {
        return false;
    }
    !(address.is_loopback()
        || address.is_unspecified()
        || address.is_multicast()
        || (segments[0] & 0xfe00) == 0xfc00
        || (segments[0] & 0xffc0) == 0xfe80
        || (segments[0] == 0x2001 && segments[1] == 0x0db8)
        || (segments[0] == 0x0100 && segments[1] == 0 && segments[2] == 0 && segments[3] == 0)
        || segments[0] == 0x2002
        || (segments[0] == 0x2001 && segments[1] == 0)
        || (segments[0] == 0x0064 && segments[1] == 0xff9b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_public_addresses() {
        for address in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.1.1",
            "100.64.0.1",
            "::1",
            "fc00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!is_global_ip(address.parse().unwrap()), "{address}");
        }
        for address in ["8.8.8.8", "1.1.1.1", "2606:4700:4700::1111"] {
            assert!(is_global_ip(address.parse().unwrap()), "{address}");
        }
    }

    #[test]
    fn validates_metadata_document_strictly() {
        let body = br#"{
            "client_id":"https://client.example/meta.json",
            "client_name":"Client",
            "redirect_uris":["https://client.example/callback"],
            "token_endpoint_auth_method":"none"
        }"#;
        let metadata = parse_client_metadata(body, "https://client.example/meta.json").unwrap();
        assert_eq!(metadata.client_name, "Client");
        let mismatched = parse_client_metadata(body, "https://other.example/meta.json");
        assert!(mismatched.is_err());
    }
}
