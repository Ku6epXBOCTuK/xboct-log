use std::sync::OnceLock;

use regex::Regex;

use super::{ARCHIVE_SEGMENT, PROJECT_ID_MAX_LENGTH, REPO_MAX_LENGTH, RESERVED_PROJECT_PREFIXES};
use crate::{AppError, Result};

fn prefix_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"^[A-Z0-9]{1,6}(?:-ARCH[1-9][0-9]*)?$").expect("a valid prefix pattern")
    })
}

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

pub fn normalize_prefix(value: &str) -> String {
    value.trim().to_uppercase()
}

pub fn project_prefix_error(prefix: &str) -> Option<String> {
    if prefix.is_empty() {
        return Some("Project prefix is required".to_string());
    }
    if !prefix_pattern().is_match(prefix) {
        return Some(
            "Project prefix must be 1-6 uppercase letters or digits, optionally followed by -ARCHn"
                .to_string(),
        );
    }
    let normalized = normalize_prefix(prefix);
    if normalized.contains(&format!("-{ARCHIVE_SEGMENT}")) {
        return Some(format!(
            "Project prefix {normalized} is reserved for archived projects"
        ));
    }
    if RESERVED_PROJECT_PREFIXES.contains(&normalized.as_str()) {
        return Some(format!("Project prefix {normalized} is reserved for plans"));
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
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }

    let rest = match scheme_pattern().find(trimmed) {
        Some(found) => trimmed[found.end()..].to_string(),
        None => match scp_pattern().captures(trimmed) {
            Some(captures) => format!("{}/{}", &captures[1], &captures[2]),
            None => trimmed.to_string(),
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

pub fn normalize_repo(value: &str) -> Option<String> {
    split_repo(value).map(|(host, path)| format!("{host}/{path}"))
}

pub fn optional_repo(value: &str) -> Result<Option<String>> {
    if value.trim().is_empty() {
        return Ok(None);
    }
    require_repo(value).map(Some)
}

pub fn require_repo(value: &str) -> Result<String> {
    if let Some(message) = repo_error(value) {
        return Err(AppError::validation(message));
    }
    normalize_repo(value).ok_or_else(|| {
        AppError::validation("Repository must look like host/owner/name".to_string())
    })
}

pub fn repo_error(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.chars().count() > REPO_MAX_LENGTH {
        return Some(format!(
            "Repository must be {REPO_MAX_LENGTH} characters or fewer"
        ));
    }
    let Some((host, path)) = split_repo(value) else {
        return Some("Repository must look like host/owner/name".to_string());
    };
    if !repo_host_pattern().is_match(&host) {
        return Some("Repository must look like host/owner/name".to_string());
    }
    let segments: Vec<&str> = path.split('/').collect();
    if segments.len() < 2
        || !segments
            .iter()
            .all(|part| repo_segment_pattern().is_match(part))
    {
        return Some("Repository must look like host/owner/name".to_string());
    }
    None
}
