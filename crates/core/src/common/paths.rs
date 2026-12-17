use std::{
    ffi::OsStr,
    path::{Component, Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelativePath(PathBuf);

impl RelativePath {
    pub fn parse(value: &str) -> Option<Self> {
        if value.is_empty() {
            return None;
        }
        let mut path = PathBuf::new();
        for segment in value.split('/') {
            path.push(normal_segment(segment)?);
        }
        Some(Self(path))
    }

    pub fn file(name: &str) -> Option<Self> {
        Some(Self(PathBuf::from(normal_segment(name)?)))
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }

    pub fn resolve_under(&self, root: &Path) -> PathBuf {
        root.join(&self.0)
    }
}

fn normal_segment(segment: &str) -> Option<&OsStr> {
    if segment.is_empty()
        || segment == "."
        || segment == ".."
        || segment.contains(['/', '\\', '\0'])
    {
        return None;
    }
    let mut components = Path::new(segment).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(name)), None) if name == OsStr::new(segment) => Some(name),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_normal_relative_path() {
        let path = RelativePath::parse("_app/immutable/app.js").unwrap();
        assert_eq!(path.as_path(), Path::new("_app/immutable/app.js"));
    }

    #[test]
    fn parses_a_single_file_name() {
        let path = RelativePath::file("xboct-log-2026-01-04.db").unwrap();
        assert_eq!(path.as_path(), Path::new("xboct-log-2026-01-04.db"));
    }

    #[test]
    fn rejects_unsafe_path_segments() {
        for raw in [
            "",
            ".",
            "..",
            "../secret.db",
            "nested/../secret.db",
            "/etc/passwd",
            "a//b",
            "a/",
            "a\\b",
            "..\\secret.db",
            "a\0b",
        ] {
            assert!(RelativePath::parse(raw).is_none(), "{raw:?}");
        }
    }

    #[test]
    fn rejects_more_than_one_segment_for_a_file_name() {
        for raw in ["", ".", "..", "nested/file.db", "nested\\file.db"] {
            assert!(RelativePath::file(raw).is_none(), "{raw:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn rejects_windows_drive_prefixes() {
        for raw in ["C:", "C:file.db", "C:/file.db"] {
            assert!(RelativePath::parse(raw).is_none(), "{raw:?}");
            assert!(RelativePath::file(raw).is_none(), "{raw:?}");
        }
    }
}
