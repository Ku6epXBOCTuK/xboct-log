use url::{Host, Url};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicOrigin {
    serialized: String,
    scheme: String,
    host: String,
    port: Option<u16>,
    loopback: bool,
}

impl PublicOrigin {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let parsed = Url::parse(raw.trim())
            .map_err(|error| format!("XBOCT_LOG_PUBLIC_URL must be an absolute URL: {error}"))?;
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err("XBOCT_LOG_PUBLIC_URL must not contain credentials".to_owned());
        }
        if parsed.query().is_some() || parsed.fragment().is_some() || parsed.path() != "/" {
            return Err(
                "XBOCT_LOG_PUBLIC_URL must contain only scheme, host and optional port".to_owned(),
            );
        }
        let scheme = parsed.scheme().to_ascii_lowercase();
        if scheme != "https" && scheme != "http" {
            return Err("XBOCT_LOG_PUBLIC_URL must use https or loopback http".to_owned());
        }
        let host = match parsed.host() {
            Some(Host::Domain(domain)) => domain.to_owned(),
            Some(Host::Ipv4(address)) => address.to_string(),
            Some(Host::Ipv6(address)) => format!("[{address}]"),
            None => return Err("XBOCT_LOG_PUBLIC_URL must contain a host".to_owned()),
        };
        let loopback = is_loopback_name(&host);
        if scheme == "http" && !loopback {
            return Err(
                "XBOCT_LOG_PUBLIC_URL must use https unless the host is loopback".to_owned(),
            );
        }
        let serialized = parsed.origin().ascii_serialization();
        Ok(Self {
            serialized,
            scheme,
            host,
            port: parsed.port(),
            loopback,
        })
    }

    pub fn loopback(host: &str, port: u16) -> Result<Self, String> {
        let trimmed = host.trim().trim_start_matches('[').trim_end_matches(']');
        let display = if trimmed == "::1" {
            "[::1]".to_owned()
        } else if trimmed.eq_ignore_ascii_case("localhost") {
            "localhost".to_owned()
        } else if trimmed
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
        {
            trimmed.to_owned()
        } else {
            return Err(format!("--host {host} is not a loopback address"));
        };
        Self::parse(&format!("http://{display}:{port}"))
    }

    pub fn parse_or_loopback(raw: Option<&str>, host: &str, port: u16) -> Result<Self, String> {
        match raw {
            Some(raw) => Self::parse(raw),
            None => Self::loopback(host, port),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.serialized
    }

    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn is_loopback(&self) -> bool {
        self.loopback
    }

    pub fn resource(&self) -> String {
        format!("{}/mcp", self.serialized)
    }

    pub fn absolute(&self, path: &str) -> String {
        format!("{}{}", self.serialized, path)
    }

    pub fn authority(&self) -> String {
        match self.port {
            Some(port) => format!("{}:{port}", self.host),
            None => self.host.clone(),
        }
    }

    pub fn allowed_hosts(&self) -> Vec<String> {
        let mut hosts = vec![self.authority()];
        if self.loopback {
            for alias in ["127.0.0.1", "localhost", "[::1]"] {
                if alias != self.host {
                    hosts.push(alias.to_owned());
                    if let Some(port) = self.port {
                        hosts.push(format!("{alias}:{port}"));
                    }
                }
            }
            if let Some(port) = self.port {
                hosts.push(format!("{}:{port}", self.host));
            }
        }
        hosts.sort();
        hosts.dedup();
        hosts
    }
}

fn is_loopback_name(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let unbracketed = host.trim_start_matches('[').trim_end_matches(']');
    unbracketed
        .parse::<std::net::IpAddr>()
        .is_ok_and(|address| address.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_public_https_origin() {
        let origin = PublicOrigin::parse("https://Tracker.Example/").unwrap();
        assert_eq!(origin.as_str(), "https://tracker.example");
        assert_eq!(origin.resource(), "https://tracker.example/mcp");
        assert_eq!(origin.allowed_hosts(), vec!["tracker.example".to_owned()]);
    }

    #[test]
    fn rejects_public_http_and_paths() {
        for value in [
            "http://tracker.example",
            "https://tracker.example/path",
            "https://user:pass@tracker.example",
            "https://tracker.example?x=1",
        ] {
            assert!(PublicOrigin::parse(value).is_err(), "{value}");
        }
    }

    #[test]
    fn allows_loopback_http_and_lists_loopback_hosts() {
        let origin = PublicOrigin::parse("http://127.0.0.1:45883").unwrap();
        assert_eq!(origin.resource(), "http://127.0.0.1:45883/mcp");
        assert!(
            origin
                .allowed_hosts()
                .contains(&"localhost:45883".to_owned())
        );
        assert!(origin.allowed_hosts().contains(&"[::1]:45883".to_owned()));
        assert!(PublicOrigin::parse("http://[::1]:45883").is_ok());
    }
}
