use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use chrono::{NaiveTime, Weekday};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub db_path: PathBuf,
    pub media_dir: PathBuf,
    pub backup_dir: PathBuf,
    pub web_dir: PathBuf,
    pub backup: BackupConfig,
    pub activity_keep_days: i64,
    pub request_log_keep_days: i64,
    pub idempotency_window_secs: i64,
    pub session_ttl_secs: i64,
    pub login_max_per_source: i64,
    pub login_max_per_user: i64,
    pub login_window_secs: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupConfig {
    pub time: NaiveTime,
    pub weekday: Weekday,
    pub daily_keep: Option<u32>,
    pub weekly_keep: Option<u32>,
    pub auto_keep: Option<u32>,
    pub auto_interval_min: NonZeroU32,
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    #[error(
        "XBOCT_LOG_DB is not set. Start the app through the xboct-log launcher, or pass --data <dir>."
    )]
    MissingDatabasePath,
    #[error("{name}: expected {expected}, got '{value}'. Fix the value or unset the variable.")]
    InvalidValue {
        name: String,
        value: String,
        expected: &'static str,
    },
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let read = |name: &str| lookup(name).filter(|value| !value.is_empty());
        let db_path = read("XBOCT_LOG_DB").ok_or(ConfigError::MissingDatabasePath)?;

        Ok(Self {
            db_path: db_path.into(),
            media_dir: read("XBOCT_LOG_MEDIA_DIR").unwrap_or_default().into(),
            backup_dir: read("XBOCT_LOG_BACKUP_DIR").unwrap_or_default().into(),
            web_dir: read("XBOCT_LOG_WEB_DIR").unwrap_or_default().into(),
            backup: backup_config(&read)?,
            activity_keep_days: activity_keep_days(&read),
            request_log_keep_days: request_log_keep_days(&read),
            idempotency_window_secs: idempotency_window_secs(&read),
            session_ttl_secs: session_ttl_secs(&read),
            login_max_per_source: positive_int(&read, "XBOCT_LOG_LOGIN_MAX_PER_SOURCE", 100),
            login_max_per_user: positive_int(&read, "XBOCT_LOG_LOGIN_MAX_PER_USER", 10),
            login_window_secs: positive_int(&read, "XBOCT_LOG_LOGIN_WINDOW_SECS", 900),
        })
    }

    pub fn sessions_db_path(&self) -> PathBuf {
        self.data_path().join("mcp-sessions.db")
    }

    pub fn auth_db_path(&self) -> PathBuf {
        self.data_path().join("auth.db")
    }

    fn data_path(&self) -> PathBuf {
        self.db_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new(""))
            .to_path_buf()
    }

    pub fn resolved_media_dir(&self) -> PathBuf {
        if self.media_dir.as_os_str().is_empty() {
            self.db_path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new(""))
                .join("media")
        } else {
            self.media_dir.clone()
        }
    }
}

fn backup_config(read: &impl Fn(&str) -> Option<String>) -> Result<BackupConfig, ConfigError> {
    let hour = backup_value(
        read,
        "XBOCT_LOG_BACKUP_HOUR",
        3,
        "an integer from 0 to 23",
        |value| value.trim().parse::<u32>().ok().filter(|hour| *hour <= 23),
    )?;
    let minute = backup_value(
        read,
        "XBOCT_LOG_BACKUP_MINUTE",
        0,
        "an integer from 0 to 59",
        |value| {
            value
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|minute| *minute <= 59)
        },
    )?;
    let time =
        NaiveTime::from_hms_opt(hour, minute, 0).ok_or_else(|| ConfigError::InvalidValue {
            name: "XBOCT_LOG_BACKUP_HOUR".to_owned(),
            value: format!("{hour}:{minute}"),
            expected: "a valid local time",
        })?;
    let weekday = backup_value(
        read,
        "XBOCT_LOG_BACKUP_WEEKDAY",
        Weekday::Sun,
        "an integer from 0 (Sunday) to 6 (Saturday)",
        |value| match value.trim().parse::<u32>().ok()? {
            0 => Some(Weekday::Sun),
            1 => Some(Weekday::Mon),
            2 => Some(Weekday::Tue),
            3 => Some(Weekday::Wed),
            4 => Some(Weekday::Thu),
            5 => Some(Weekday::Fri),
            6 => Some(Weekday::Sat),
            _ => None,
        },
    )?;
    Ok(BackupConfig {
        time,
        weekday,
        daily_keep: backup_keep(read, "XBOCT_LOG_BACKUP_DAILY_KEEP", 7)?,
        weekly_keep: backup_keep(read, "XBOCT_LOG_BACKUP_WEEKLY_KEEP", 4)?,
        auto_keep: backup_keep(read, "XBOCT_LOG_BACKUP_AUTO_KEEP", 48)?,
        auto_interval_min: backup_value(
            read,
            "XBOCT_LOG_BACKUP_AUTO_INTERVAL_MIN",
            NonZeroU32::new(30).unwrap(),
            "a positive integer",
            |value| value.trim().parse::<u32>().ok().and_then(NonZeroU32::new),
        )?,
        disabled: read("XBOCT_LOG_BACKUP_DISABLED")
            .is_some_and(|value| value != "0" && !value.eq_ignore_ascii_case("false")),
    })
}

fn backup_keep(
    read: &impl Fn(&str) -> Option<String>,
    name: &str,
    fallback: u32,
) -> Result<Option<u32>, ConfigError> {
    backup_value(
        read,
        name,
        Some(fallback),
        "a non-negative integer",
        |value| match value.trim().parse::<i64>().ok()? {
            0 => Some(None),
            count => u32::try_from(count).ok().map(Some),
        },
    )
}

fn backup_value<T>(
    read: &impl Fn(&str) -> Option<String>,
    name: &str,
    fallback: T,
    expected: &'static str,
    parse: impl Fn(&str) -> Option<T>,
) -> Result<T, ConfigError> {
    let Some(value) = read(name) else {
        return Ok(fallback);
    };
    parse(&value).ok_or_else(|| ConfigError::InvalidValue {
        name: name.to_owned(),
        value,
        expected,
    })
}

fn activity_keep_days(lookup: &impl Fn(&str) -> Option<String>) -> i64 {
    let days = lookup("XBOCT_LOG_ACTIVITY_KEEP_DAYS")
        .and_then(|value| parse_int(&value))
        .unwrap_or(365);
    if days > 0 { days } else { 365 }
}

fn request_log_keep_days(lookup: &impl Fn(&str) -> Option<String>) -> i64 {
    let days = lookup("XBOCT_LOG_REQUEST_LOG_KEEP_DAYS")
        .and_then(|value| parse_int(&value))
        .unwrap_or(30);
    if days > 0 { days } else { 30 }
}

fn idempotency_window_secs(lookup: &impl Fn(&str) -> Option<String>) -> i64 {
    let secs = lookup("XBOCT_LOG_IDEMPOTENCY_WINDOW_SECS")
        .and_then(|value| parse_int(&value))
        .unwrap_or(300);
    if secs > 0 { secs } else { 300 }
}

fn session_ttl_secs(lookup: &impl Fn(&str) -> Option<String>) -> i64 {
    let secs = lookup("XBOCT_LOG_SESSION_TTL_SECS")
        .and_then(|value| parse_int(&value))
        .unwrap_or(604_800);
    if secs > 0 { secs } else { 604_800 }
}

fn positive_int(lookup: &impl Fn(&str) -> Option<String>, name: &str, fallback: i64) -> i64 {
    lookup(name)
        .and_then(|value| parse_int(&value))
        .filter(|value| *value > 0)
        .unwrap_or(fallback)
}

fn parse_int(value: &str) -> Option<i64> {
    let text = value.trim_start();
    let (sign, digits) = match text.as_bytes().first() {
        Some(b'-') => (-1, &text[1..]),
        Some(b'+') => (1, &text[1..]),
        _ => (1, text),
    };
    let end = digits
        .find(|character: char| !character.is_ascii_digit())
        .unwrap_or(digits.len());
    if end == 0 {
        return None;
    }
    digits[..end].parse::<i64>().ok().map(|value| value * sign)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let pairs: HashMap<String, String> = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        move |name| pairs.get(name).cloned()
    }

    #[test]
    fn requires_the_database_path() {
        let error = Config::from_lookup(lookup(&[])).unwrap_err();
        assert_eq!(error, ConfigError::MissingDatabasePath);
    }

    #[test]
    fn applies_the_documented_defaults() {
        let config = Config::from_lookup(lookup(&[("XBOCT_LOG_DB", "tasks.db")])).unwrap();

        assert_eq!(config.db_path, PathBuf::from("tasks.db"));
        assert_eq!(config.media_dir, PathBuf::new());
        assert_eq!(config.backup_dir, PathBuf::new());
        assert_eq!(
            config.backup,
            BackupConfig {
                time: NaiveTime::from_hms_opt(3, 0, 0).unwrap(),
                weekday: Weekday::Sun,
                daily_keep: Some(7),
                weekly_keep: Some(4),
                auto_keep: Some(48),
                auto_interval_min: NonZeroU32::new(30).unwrap(),
                disabled: false,
            }
        );
        assert_eq!(config.activity_keep_days, 365);
        assert_eq!(config.request_log_keep_days, 30);
        assert_eq!(config.idempotency_window_secs, 300);
        assert_eq!(config.session_ttl_secs, 604_800);
        assert_eq!(config.login_max_per_source, 100);
        assert_eq!(config.login_max_per_user, 10);
        assert_eq!(config.login_window_secs, 900);
    }

    #[test]
    fn keeps_the_sessions_database_next_to_the_main_database() {
        let config = Config::from_lookup(lookup(&[("XBOCT_LOG_DB", "C:/data/tasks.db")])).unwrap();
        assert_eq!(
            config.sessions_db_path(),
            PathBuf::from("C:/data/mcp-sessions.db")
        );

        let config = Config::from_lookup(lookup(&[("XBOCT_LOG_DB", "tasks.db")])).unwrap();
        assert_eq!(config.sessions_db_path(), PathBuf::from("mcp-sessions.db"));
    }

    #[test]
    fn keeps_the_auth_database_next_to_the_main_database() {
        let config = Config::from_lookup(lookup(&[("XBOCT_LOG_DB", "C:/data/tasks.db")])).unwrap();
        assert_eq!(config.auth_db_path(), PathBuf::from("C:/data/auth.db"));

        let config = Config::from_lookup(lookup(&[("XBOCT_LOG_DB", "tasks.db")])).unwrap();
        assert_eq!(config.auth_db_path(), PathBuf::from("auth.db"));
    }

    #[test]
    fn reads_the_environment() {
        let config = Config::from_lookup(lookup(&[
            ("XBOCT_LOG_DB", "C:/data/tasks.db"),
            ("XBOCT_LOG_MEDIA_DIR", "C:/data/media"),
            ("XBOCT_LOG_BACKUP_DIR", "C:/data/backups"),
            ("XBOCT_LOG_BACKUP_HOUR", "5"),
            ("XBOCT_LOG_BACKUP_MINUTE", "15"),
            ("XBOCT_LOG_BACKUP_WEEKDAY", "1"),
            ("XBOCT_LOG_BACKUP_DAILY_KEEP", "10"),
            ("XBOCT_LOG_BACKUP_WEEKLY_KEEP", "6"),
            ("XBOCT_LOG_BACKUP_AUTO_KEEP", "12"),
            ("XBOCT_LOG_BACKUP_AUTO_INTERVAL_MIN", "45"),
            ("XBOCT_LOG_BACKUP_DISABLED", "yes"),
            ("XBOCT_LOG_ACTIVITY_KEEP_DAYS", "30"),
            ("XBOCT_LOG_REQUEST_LOG_KEEP_DAYS", "14"),
            ("XBOCT_LOG_IDEMPOTENCY_WINDOW_SECS", "120"),
            ("XBOCT_LOG_SESSION_TTL_SECS", "900"),
            ("XBOCT_LOG_LOGIN_MAX_PER_SOURCE", "200"),
            ("XBOCT_LOG_LOGIN_MAX_PER_USER", "5"),
            ("XBOCT_LOG_LOGIN_WINDOW_SECS", "60"),
        ]))
        .unwrap();

        assert_eq!(config.media_dir, PathBuf::from("C:/data/media"));
        assert_eq!(config.backup_dir, PathBuf::from("C:/data/backups"));
        assert_eq!(
            config.backup.time,
            NaiveTime::from_hms_opt(5, 15, 0).unwrap()
        );
        assert_eq!(config.backup.weekday, Weekday::Mon);
        assert_eq!(config.backup.daily_keep, Some(10));
        assert_eq!(config.backup.weekly_keep, Some(6));
        assert_eq!(config.backup.auto_keep, Some(12));
        assert_eq!(config.backup.auto_interval_min.get(), 45);
        assert!(config.backup.disabled);
        assert_eq!(config.activity_keep_days, 30);
        assert_eq!(config.request_log_keep_days, 14);
        assert_eq!(config.idempotency_window_secs, 120);
        assert_eq!(config.session_ttl_secs, 900);
        assert_eq!(config.login_max_per_source, 200);
        assert_eq!(config.login_max_per_user, 5);
        assert_eq!(config.login_window_secs, 60);
    }

    #[test]
    fn replaces_non_positive_login_limits_with_defaults() {
        let config = Config::from_lookup(lookup(&[
            ("XBOCT_LOG_DB", "tasks.db"),
            ("XBOCT_LOG_LOGIN_MAX_PER_SOURCE", "0"),
            ("XBOCT_LOG_LOGIN_MAX_PER_USER", "-3"),
            ("XBOCT_LOG_LOGIN_WINDOW_SECS", "never"),
        ]))
        .unwrap();

        assert_eq!(config.login_max_per_source, 100);
        assert_eq!(config.login_max_per_user, 10);
        assert_eq!(config.login_window_secs, 900);
    }

    #[test]
    fn treats_an_empty_path_as_absent() {
        let config = Config::from_lookup(lookup(&[
            ("XBOCT_LOG_DB", "tasks.db"),
            ("XBOCT_LOG_MEDIA_DIR", ""),
        ]))
        .unwrap();

        assert_eq!(config.media_dir, PathBuf::new());
    }

    #[test]
    fn rejects_invalid_backup_values() {
        for (name, value) in [
            ("XBOCT_LOG_BACKUP_HOUR", "999999999999"),
            ("XBOCT_LOG_BACKUP_HOUR", "5abc"),
            ("XBOCT_LOG_BACKUP_HOUR", "24"),
            ("XBOCT_LOG_BACKUP_MINUTE", "60"),
            ("XBOCT_LOG_BACKUP_WEEKDAY", "7"),
            ("XBOCT_LOG_BACKUP_DAILY_KEEP", "-1"),
            ("XBOCT_LOG_BACKUP_AUTO_INTERVAL_MIN", "0"),
        ] {
            let error = Config::from_lookup(lookup(&[("XBOCT_LOG_DB", "tasks.db"), (name, value)]))
                .unwrap_err();
            assert!(
                matches!(&error, ConfigError::InvalidValue { name: field, .. } if field == name),
                "{name}={value}: {error}"
            );
        }
    }

    #[test]
    fn treats_zero_backup_keep_as_unlimited() {
        let config = Config::from_lookup(lookup(&[
            ("XBOCT_LOG_DB", "tasks.db"),
            ("XBOCT_LOG_BACKUP_DAILY_KEEP", "0"),
            ("XBOCT_LOG_BACKUP_WEEKLY_KEEP", "0"),
            ("XBOCT_LOG_BACKUP_AUTO_KEEP", "0"),
        ]))
        .unwrap();

        assert_eq!(config.backup.daily_keep, None);
        assert_eq!(config.backup.weekly_keep, None);
        assert_eq!(config.backup.auto_keep, None);
    }

    #[test]
    fn accepts_a_leading_number_for_activity_days() {
        let config = Config::from_lookup(lookup(&[
            ("XBOCT_LOG_DB", "tasks.db"),
            ("XBOCT_LOG_ACTIVITY_KEEP_DAYS", "30 days"),
        ]))
        .unwrap();

        assert_eq!(config.activity_keep_days, 30);
    }

    #[test]
    fn replaces_a_non_positive_activity_window() {
        for value in ["0", "-5", "never"] {
            let config = Config::from_lookup(lookup(&[
                ("XBOCT_LOG_DB", "tasks.db"),
                ("XBOCT_LOG_ACTIVITY_KEEP_DAYS", value),
            ]))
            .unwrap();

            assert_eq!(config.activity_keep_days, 365);
        }
    }

    #[test]
    fn replaces_a_non_positive_request_log_window() {
        for value in ["0", "-5", "never"] {
            let config = Config::from_lookup(lookup(&[
                ("XBOCT_LOG_DB", "tasks.db"),
                ("XBOCT_LOG_REQUEST_LOG_KEEP_DAYS", value),
            ]))
            .unwrap();

            assert_eq!(config.request_log_keep_days, 30);
        }
    }

    #[test]
    fn reads_the_backup_flag_like_the_node_parser() {
        for (value, expected) in [
            ("1", true),
            ("true", true),
            ("yes", true),
            ("TRUE", true),
            ("on", true),
            ("0", false),
            ("false", false),
            ("FALSE", false),
        ] {
            let config = Config::from_lookup(lookup(&[
                ("XBOCT_LOG_DB", "tasks.db"),
                ("XBOCT_LOG_BACKUP_DISABLED", value),
            ]))
            .unwrap();

            assert_eq!(config.backup.disabled, expected, "{value}");
        }
    }
}
