use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::{HeaderMap, request::Parts};
use axum::response::{IntoResponse, Response};
use xboct_log_core::AppError;

use crate::oauth::PublicOrigin;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RequestPolicy {
    Direct,
    LoopbackProxy,
}

impl RequestPolicy {
    pub(crate) fn from_public_origin(origin: &PublicOrigin) -> Self {
        if origin.scheme() == "https" {
            Self::LoopbackProxy
        } else {
            Self::Direct
        }
    }

    pub(crate) fn resolve(self, peer: SocketAddr, headers: &HeaderMap) -> RequestInfo {
        let peer_ip = peer.ip();
        if self != Self::LoopbackProxy || !peer_ip.is_loopback() {
            return RequestInfo::Direct { peer: peer_ip };
        }
        let has_forwarded =
            headers.contains_key("x-forwarded-proto") || headers.contains_key("x-forwarded-for");
        if !has_forwarded {
            return RequestInfo::Direct { peer: peer_ip };
        }
        RequestInfo::Proxied {
            client: forwarded_client(headers).unwrap_or(peer_ip),
            scheme: forwarded_scheme(headers),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RequestScheme {
    Http,
    Https,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SessionChannel {
    Secure,
    LocalHttp,
    Forbidden,
}

impl SessionChannel {
    pub(crate) fn cookie_secure(self) -> Option<bool> {
        match self {
            Self::Secure => Some(true),
            Self::LocalHttp => Some(false),
            Self::Forbidden => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RequestInfo {
    Direct {
        peer: IpAddr,
    },
    Proxied {
        client: IpAddr,
        scheme: Option<RequestScheme>,
    },
}

impl RequestInfo {
    pub(crate) fn client_ip(self) -> IpAddr {
        match self {
            Self::Direct { peer } => peer,
            Self::Proxied { client, .. } => client,
        }
    }

    pub(crate) fn session_channel(self) -> SessionChannel {
        match self {
            Self::Direct { peer } if peer.is_loopback() => SessionChannel::LocalHttp,
            Self::Proxied {
                scheme: Some(RequestScheme::Https),
                ..
            } => SessionChannel::Secure,
            Self::Direct { .. } | Self::Proxied { .. } => SessionChannel::Forbidden,
        }
    }
}

impl<S> FromRequestParts<S> for RequestInfo
where
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let policy = parts
            .extensions
            .get::<RequestPolicy>()
            .copied()
            .ok_or_else(|| {
                crate::error_response(&AppError::unexpected("the request policy is missing"))
            })?;
        let ConnectInfo(peer) = ConnectInfo::<SocketAddr>::from_request_parts(parts, state)
            .await
            .map_err(IntoResponse::into_response)?;
        Ok(policy.resolve(peer, &parts.headers))
    }
}

fn forwarded_scheme(headers: &HeaderMap) -> Option<RequestScheme> {
    let value = headers
        .get_all("x-forwarded-proto")
        .iter()
        .next_back()?
        .to_str()
        .ok()?;
    let token = value.rsplit(',').next()?.trim();
    if token.eq_ignore_ascii_case("https") {
        Some(RequestScheme::Https)
    } else if token.eq_ignore_ascii_case("http") {
        Some(RequestScheme::Http)
    } else {
        None
    }
}

fn forwarded_client(headers: &HeaderMap) -> Option<IpAddr> {
    headers
        .get_all("x-forwarded-for")
        .iter()
        .rev()
        .find_map(|value| {
            value
                .to_str()
                .ok()?
                .rsplit(',')
                .find_map(|part| part.trim().parse::<IpAddr>().ok())
        })
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, Ipv6Addr};

    use axum::http::HeaderValue;

    use super::*;

    fn peer(ip: &str) -> SocketAddr {
        SocketAddr::new(ip.parse().unwrap(), 41000)
    }

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.append(*name, HeaderValue::from_static(value));
        }
        headers
    }

    #[test]
    fn derives_the_policy_from_the_public_origin_scheme() {
        let https = PublicOrigin::parse("https://tracker.example").unwrap();
        let http = PublicOrigin::parse("http://127.0.0.1:45883").unwrap();
        assert_eq!(
            RequestPolicy::from_public_origin(&https),
            RequestPolicy::LoopbackProxy
        );
        assert_eq!(
            RequestPolicy::from_public_origin(&http),
            RequestPolicy::Direct
        );
    }

    #[test]
    fn direct_policy_ignores_forwarded_headers() {
        let headers = headers(&[
            ("x-forwarded-proto", "https"),
            ("x-forwarded-for", "203.0.113.5"),
        ]);
        let loopback = RequestPolicy::Direct.resolve(peer("127.0.0.1"), &headers);
        assert_eq!(
            loopback,
            RequestInfo::Direct {
                peer: IpAddr::V4(Ipv4Addr::LOCALHOST)
            }
        );
        assert_eq!(loopback.client_ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert_eq!(loopback.session_channel(), SessionChannel::LocalHttp);
    }

    #[test]
    fn direct_loopback_without_headers_is_a_local_channel() {
        let info = RequestPolicy::LoopbackProxy.resolve(peer("127.0.0.1"), &HeaderMap::new());
        assert_eq!(
            info,
            RequestInfo::Direct {
                peer: IpAddr::V4(Ipv4Addr::LOCALHOST)
            }
        );
        assert_eq!(info.session_channel(), SessionChannel::LocalHttp);
    }

    #[test]
    fn loopback_proxy_derives_https_client_and_secure_channel() {
        let headers = headers(&[
            ("x-forwarded-proto", " https "),
            ("x-forwarded-for", "203.0.113.5, 192.0.2.1"),
        ]);
        let info = RequestPolicy::LoopbackProxy.resolve(peer("127.0.0.1"), &headers);
        assert_eq!(
            info,
            RequestInfo::Proxied {
                client: "192.0.2.1".parse().unwrap(),
                scheme: Some(RequestScheme::Https)
            }
        );
        assert_eq!(info.client_ip(), "192.0.2.1".parse::<IpAddr>().unwrap());
        assert_eq!(info.session_channel(), SessionChannel::Secure);
    }

    #[test]
    fn proxied_http_or_missing_scheme_is_forbidden_for_sessions() {
        let http = headers(&[
            ("x-forwarded-proto", "http"),
            ("x-forwarded-for", "192.0.2.1"),
        ]);
        let info = RequestPolicy::LoopbackProxy.resolve(peer("127.0.0.1"), &http);
        assert_eq!(info.session_channel(), SessionChannel::Forbidden);
        assert_eq!(info.session_channel().cookie_secure(), None);

        let missing = headers(&[("x-forwarded-for", "192.0.2.1")]);
        let info = RequestPolicy::LoopbackProxy.resolve(peer("127.0.0.1"), &missing);
        assert_eq!(
            info,
            RequestInfo::Proxied {
                client: "192.0.2.1".parse().unwrap(),
                scheme: None
            }
        );
        assert_eq!(info.session_channel(), SessionChannel::Forbidden);
    }

    #[test]
    fn non_loopback_peer_cannot_supply_forwarded_headers() {
        let headers = headers(&[
            ("x-forwarded-proto", "https"),
            ("x-forwarded-for", "192.0.2.1"),
        ]);
        let remote: IpAddr = "192.0.2.20".parse().unwrap();
        let info = RequestPolicy::LoopbackProxy.resolve(peer("192.0.2.20"), &headers);
        assert_eq!(info, RequestInfo::Direct { peer: remote });
        assert_eq!(info.client_ip(), remote);
        assert_eq!(info.session_channel(), SessionChannel::Forbidden);
    }

    #[test]
    fn malformed_forwarded_values_fail_closed() {
        let headers = headers(&[
            ("x-forwarded-proto", "gopher"),
            ("x-forwarded-for", "not an ip"),
        ]);
        let info = RequestPolicy::LoopbackProxy.resolve(peer("127.0.0.1"), &headers);
        assert_eq!(
            info,
            RequestInfo::Proxied {
                client: IpAddr::V4(Ipv4Addr::LOCALHOST),
                scheme: None
            }
        );
        assert_eq!(info.session_channel(), SessionChannel::Forbidden);
    }

    #[test]
    fn parses_comma_lists_and_ipv6_forwarded_values() {
        let headers = headers(&[
            ("x-forwarded-proto", "http, HTTPS"),
            ("x-forwarded-for", "bad, 2001:db8::1, also-bad"),
        ]);
        let info = RequestPolicy::LoopbackProxy.resolve(peer("::1"), &headers);
        assert_eq!(
            info,
            RequestInfo::Proxied {
                client: IpAddr::V6("2001:db8::1".parse::<Ipv6Addr>().unwrap()),
                scheme: Some(RequestScheme::Https)
            }
        );
        assert_eq!(info.session_channel(), SessionChannel::Secure);
    }
}
