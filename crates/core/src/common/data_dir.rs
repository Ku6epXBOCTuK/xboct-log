use std::path::{Path, PathBuf};

use crate::APP_NAME;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDir {
    root: PathBuf,
}

impl DataDir {
    pub fn new(path: impl Into<PathBuf>) -> Result<Self, String> {
        let root = std::path::absolute(path.into())
            .map_err(|error| format!("cannot resolve the data folder: {error}"))?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn db(&self) -> PathBuf {
        self.root.join(format!("{APP_NAME}.db"))
    }

    pub fn auth_db(&self) -> PathBuf {
        self.root.join("auth.db")
    }

    pub fn sessions_db(&self) -> PathBuf {
        self.root.join("mcp-sessions.db")
    }

    pub fn media(&self) -> PathBuf {
        self.root.join("media")
    }

    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }

    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }

    pub fn log_file(&self) -> PathBuf {
        self.logs().join(format!("{APP_NAME}.log"))
    }

    pub fn instance_file(&self) -> PathBuf {
        self.root.join("instance.json")
    }

    pub fn instance_id_file(&self) -> PathBuf {
        self.root.join("instance.id")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_every_path_from_one_root() {
        let root = xboct_log_test_support::scratch_dir("data-dir");
        let data = DataDir::new(&root).unwrap();

        assert_eq!(data.root(), root.as_path());
        assert_eq!(data.db(), root.join("xboct-log.db"));
        assert_eq!(data.auth_db(), root.join("auth.db"));
        assert_eq!(data.sessions_db(), root.join("mcp-sessions.db"));
        assert_eq!(data.media(), root.join("media"));
        assert_eq!(data.backups(), root.join("backups"));
        assert_eq!(data.logs(), root.join("logs"));
        assert_eq!(data.log_file(), root.join("logs").join("xboct-log.log"));
        assert_eq!(data.instance_file(), root.join("instance.json"));
        assert_eq!(data.instance_id_file(), root.join("instance.id"));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn resolves_a_relative_root_to_an_absolute_path() {
        let data = DataDir::new(".").unwrap();
        assert!(data.root().is_absolute());
        assert_eq!(data.db().parent(), Some(data.root()));
    }
}
