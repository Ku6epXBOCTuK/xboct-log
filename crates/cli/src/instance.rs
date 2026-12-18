use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::Path,
};

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use xboct_log_core::DataDir;

pub struct InstanceId;

impl InstanceId {
    pub fn read_or_create(data: &DataDir) -> Result<String, String> {
        let path = data.instance_id_file();
        match fs::read_to_string(&path) {
            Ok(text) => parse(&text, &path),
            Err(error) if error.kind() == ErrorKind::NotFound => create(data.root(), &path),
            Err(error) => Err(format!("cannot read {}: {error}", path.display())),
        }
    }
}

fn create(data_dir: &Path, path: &Path) -> Result<String, String> {
    fs::create_dir_all(data_dir)
        .map_err(|error| format!("cannot create {}: {error}", data_dir.display()))?;
    let id = Uuid::now_v7().simple().to_string();
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut file| file.write_all(format!("{id}\n").as_bytes()));
    match written {
        Ok(()) => Ok(id),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            let text = fs::read_to_string(path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            parse(&text, path)
        }
        Err(error) => Err(format!("cannot write {}: {error}", path.display())),
    }
}

fn parse(text: &str, path: &Path) -> Result<String, String> {
    let id = text.trim();
    if id.is_empty() {
        return Err(format!("{} is empty", path.display()));
    }
    Ok(id.to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instance {
    pub pid: u32,
    pub port: u16,
    pub url: String,
    pub version: String,
}

impl Instance {
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }

    pub fn read(path: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn remove(path: &Path) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_the_id_once_and_reads_it_back() {
        let dir = xboct_log_test_support::scratch_dir("instance-id");
        let data = DataDir::new(&dir).unwrap();

        let first = InstanceId::read_or_create(&data).unwrap();
        let second = InstanceId::read_or_create(&data).unwrap();

        assert_eq!(first, second);
        assert_eq!(first.len(), 32);
        assert!(first.chars().all(|character| character.is_ascii_hexdigit()));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_an_empty_id_file() {
        let dir = xboct_log_test_support::scratch_dir("instance-id-empty");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("instance.id"), " \n").unwrap();

        let error = InstanceId::read_or_create(&DataDir::new(&dir).unwrap()).unwrap_err();

        assert!(error.contains("instance.id"), "{error}");
        assert!(error.contains("empty"), "{error}");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn round_trips_through_the_file() {
        let dir = xboct_log_test_support::scratch_dir("instance");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("instance.json");
        let instance = Instance {
            pid: 42,
            port: 45881,
            url: "http://127.0.0.1:45881/".to_string(),
            version: "0.9.0".to_string(),
        };

        instance.write(&path).unwrap();
        assert_eq!(Instance::read(&path), Some(instance));

        Instance::remove(&path);
        assert_eq!(Instance::read(&path), None);
        Instance::remove(&path);

        let _ = std::fs::remove_dir_all(dir);
    }
}
