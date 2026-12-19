use std::fmt;
use std::sync::OnceLock;

use regex::Regex;

use super::{ARCHIVE_SEGMENT, PROJECT_ID_MAX_LENGTH, REPO_MAX_LENGTH, RESERVED_PROJECT_PREFIXES};
use crate::ids::Prefix;
use crate::{Result, WorkspaceError};

fn repo_host_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"^(?i)[a-z0-9](?:[a-z0-9.-]*[a-z0-9])?(?::\d{1,5})?$")
            .expect("a valid repository host pattern")
    })
}

fn repo_segment_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"^[A-Za-z0-9._-]+$").expect("a valid repository segment"))
}

fn scheme_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"(?i)^[a-z][a-z0-9+.-]*://").expect("a valid repository scheme pattern")
    })
}

fn scp_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"^[^@/\s]+@([^:/\s]+):(.+)$").expect("a valid ssh repository pattern")
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoKey(String);

impl RepoKey {
    pub fn parse(value: &str) -> std::result::Result<Self, WorkspaceError> {
        let trimmed = value.trim();
        if trimmed.chars().count() > REPO_MAX_LENGTH {
            return Err(WorkspaceError::RepositoryTooLong {
                max: REPO_MAX_LENGTH,
            });
        }
        let (host, path) = split_repo(trimmed).ok_or(WorkspaceError::RepositoryInvalid)?;
        if !repo_host_pattern().is_match(&host) {
            return Err(WorkspaceError::RepositoryInvalid);
        }
        let segments: Vec<&str> = path.split('/').collect();
        if segments.len() < 2
            || !segments
                .iter()
                .all(|part| repo_segment_pattern().is_match(part))
        {
            return Err(WorkspaceError::RepositoryInvalid);
        }
        let mut canonical = format!("{host}/{path}");
        canonical.make_ascii_lowercase();
        Ok(Self(canonical))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RepoKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

pub fn normalize_prefix(value: &str) -> String {
    value.trim().to_uppercase()
}

pub fn project_prefix_error(prefix: &str) -> Option<WorkspaceError> {
    if prefix.is_empty() {
        return Some(WorkspaceError::ProjectPrefixRequired);
    }
    let normalized = normalize_prefix(prefix);
    if prefix != normalized || Prefix::parse(&normalized).is_err() {
        return Some(WorkspaceError::ProjectPrefixInvalid);
    }
    if normalized.contains(&format!("-{ARCHIVE_SEGMENT}")) {
        return Some(WorkspaceError::ProjectPrefixArchived { prefix: normalized });
    }
    if RESERVED_PROJECT_PREFIXES.contains(&normalized.as_str()) {
        return Some(WorkspaceError::ProjectPrefixReserved { prefix: normalized });
    }
    None
}

pub fn slugify_project_slug(name: &str) -> String {
    let slug = name
        .trim()
        .to_lowercase()
        .replace(|character: char| !character.is_ascii_alphanumeric(), "-")
        .trim_matches('-')
        .chars()
        .take(PROJECT_ID_MAX_LENGTH)
        .collect::<String>();
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "project".to_string()
    } else {
        slug.to_string()
    }
}

pub fn archive_base<'a>(value: &'a str, segment: &str) -> &'a str {
    let marker = format!("-{segment}");
    value
        .rsplit_once(marker.as_str())
        .map_or(value, |(base, _)| base)
}

fn split_repo(value: &str) -> Option<(String, String)> {
    if value.is_empty() {
        return None;
    }

    let rest = match scheme_pattern().find(value) {
        Some(found) => value[found.end()..].to_string(),
        None => match scp_pattern().captures(value) {
            Some(captures) => format!("{}/{}", &captures[1], &captures[2]),
            None => value.to_string(),
        },
    };

    let slash = rest.find('/')?;
    let host = rest[..slash]
        .rsplit_once('@')
        .map_or(&rest[..slash], |(_, host)| host)
        .to_lowercase();
    let mut path = rest[slash + 1..].to_string();
    trim_trailing_slashes(&mut path);
    if path.to_lowercase().ends_with(".git") {
        path.truncate(path.len() - 4);
    }
    trim_trailing_slashes(&mut path);
    if host.is_empty() || path.is_empty() {
        return None;
    }
    if path
        .split('/')
        .any(|segment| segment == "." || segment == "..")
    {
        return None;
    }
    Some((host, path))
}

fn trim_trailing_slashes(value: &mut String) {
    while value.ends_with('/') {
        value.pop();
    }
}

pub fn optional_repo(value: &str) -> Result<Option<String>> {
    if value.trim().is_empty() {
        return Ok(None);
    }
    require_repo(value).map(Some)
}

pub fn require_repo(value: &str) -> Result<String> {
    RepoKey::parse(value)
        .map(|key| key.as_str().to_owned())
        .map_err(Into::into)
}
