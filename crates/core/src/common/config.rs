use std::num::NonZeroU32;

use chrono::{NaiveTime, Weekday};

use crate::DataDir;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub data: DataDir,
    pub backup: BackupConfig,
    pub activity_keep_days: i64,
    pub request_log_keep_days: i64,
    pub idempotency_window_secs: i64,
    pub session_ttl_secs: i64,
    pub login_max_per_source: i64,
    pub login_max_per_user: i64,
    pub login_window_secs: i64,
    pub password_min_length: usize,
    pub public_url: Option<String>,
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
    #[error("{name}: expected {expected}, got '{value}'. Fix the value or unset the variable.")]
    InvalidValue {
        name: String,
        value: String,
        expected: &'static str,
    },
}

impl Config {
    pub fn from_env(data: DataDir) -> Result<Self, ConfigError> {
        Self::from_lookup(data, |name| std::env::var(name).ok())
    }

    pub fn from_lookup(
        data: DataDir,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, ConfigError> {
        let read = |name: &str| lookup(name).filter(|value| !value.is_empty());

        Ok(Self {
            data,
            backup: backup_config(&read)?,
            activity_keep_days: activity_keep_days(&read),
            request_log_keep_days: request_log_keep_days(&read),
            idempotency_window_secs: idempotency_window_secs(&read),
            session_ttl_secs: session_ttl_secs(&read),
            login_max_per_source: positive_int(&read, "XBOCT_LOG_LOGIN_MAX_PER_SOURCE", 100),
            login_max_per_user: positive_int(&read, "XBOCT_LOG_LOGIN_MAX_PER_USER", 10),
            login_window_secs: positive_int(&read, "XBOCT_LOG_LOGIN_WINDOW_SECS", 900),
            password_min_length: password_min_length(&read)?,
            public_url: read("XBOCT_LOG_PUBLIC_URL"),
        })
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

fn password_min_length(read: &impl Fn(&str) -> Option<String>) -> Result<usize, ConfigError> {
    let name = "XBOCT_LOG_PASSWORD_MIN_LENGTH";
    let Some(value) = read(name) else {
        return Ok(12);
    };
    value
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|length| (1..=4096).contains(length))
        .ok_or_else(|| ConfigError::InvalidValue {
            name: name.to_owned(),
            value,
            expected: "an integer from 1 to 4096",
        })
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

    fn data() -> DataDir {
        DataDir::new("data").unwrap()
    }

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let pairs: HashMap<String, String> = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        move |name| pairs.get(name).cloned()
    }

    #[test]
    fn ignores_path_variables_outside_the_data_folder() {
        let config = Config::from_lookup(
            data(),
            lookup(&[
                ("XBOCT_LOG_DB", "C:/other/tasks.db"),
                ("XBOCT_LOG_MEDIA_DIR", "C:/other/media"),
                ("XBOCT_LOG_BACKUP_DIR", "C:/other/backups"),
            ]),
        )
        .unwrap();

        let root = config.data.root();
        assert_eq!(config.data.db(), root.join("xboct-log.db"));
        assert_eq!(config.data.media(), root.join("media"));
        assert_eq!(config.data.backups(), root.join("backups"));
    }

    #[test]
    fn applies_the_documented_defaults() {
        let config = Config::from_lookup(data(), lookup(&[])).unwrap();

        assert_eq!(config.data, data());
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
        assert_eq!(config.password_min_length, 12);
        assert_eq!(config.public_url, None);
    }

    #[test]
    fn reads_the_environment() {
        let config = Config::from_lookup(
            data(),
            lookup(&[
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
                ("XBOCT_LOG_PASSWORD_MIN_LENGTH", "4"),
                ("XBOCT_LOG_PUBLIC_URL", "https://tracker.example"),
            ]),
        )
        .unwrap();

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
        assert_eq!(config.password_min_length, 4);
        assert_eq!(
            config.public_url.as_deref(),
            Some("https://tracker.example")
        );
    }

    #[test]
    fn replaces_non_positive_login_limits_with_defaults() {
        let config = Config::from_lookup(
            data(),
            lookup(&[
                ("XBOCT_LOG_LOGIN_MAX_PER_SOURCE", "0"),
                ("XBOCT_LOG_LOGIN_MAX_PER_USER", "-3"),
                ("XBOCT_LOG_LOGIN_WINDOW_SECS", "never"),
            ]),
        )
        .unwrap();

        assert_eq!(config.login_max_per_source, 100);
        assert_eq!(config.login_max_per_user, 10);
        assert_eq!(config.login_window_secs, 900);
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
            ("XBOCT_LOG_PASSWORD_MIN_LENGTH", "0"),
            ("XBOCT_LOG_PASSWORD_MIN_LENGTH", "4097"),
            ("XBOCT_LOG_PASSWORD_MIN_LENGTH", "abc"),
        ] {
            let error = Config::from_lookup(
                data(),
                lookup(&[("XBOCT_LOG_DB", "tasks.db"), (name, value)]),
            )
            .unwrap_err();
            assert!(
                matches!(&error, ConfigError::InvalidValue { name: field, .. } if field == name),
                "{name}={value}: {error}"
            );
        }
    }

    #[test]
    fn treats_zero_backup_keep_as_unlimited() {
        let config = Config::from_lookup(
            data(),
            lookup(&[
                ("XBOCT_LOG_BACKUP_DAILY_KEEP", "0"),
                ("XBOCT_LOG_BACKUP_WEEKLY_KEEP", "0"),
                ("XBOCT_LOG_BACKUP_AUTO_KEEP", "0"),
            ]),
        )
        .unwrap();

        assert_eq!(config.backup.daily_keep, None);
        assert_eq!(config.backup.weekly_keep, None);
        assert_eq!(config.backup.auto_keep, None);
    }

    #[test]
    fn accepts_a_leading_number_for_activity_days() {
        let config = Config::from_lookup(
            data(),
            lookup(&[("XBOCT_LOG_ACTIVITY_KEEP_DAYS", "30 days")]),
        )
        .unwrap();

        assert_eq!(config.activity_keep_days, 30);
    }

    #[test]
    fn replaces_a_non_positive_activity_window() {
        for value in ["0", "-5", "never"] {
            let config =
                Config::from_lookup(data(), lookup(&[("XBOCT_LOG_ACTIVITY_KEEP_DAYS", value)]))
                    .unwrap();

            assert_eq!(config.activity_keep_days, 365);
        }
    }

    #[test]
    fn replaces_a_non_positive_request_log_window() {
        for value in ["0", "-5", "never"] {
            let config = Config::from_lookup(
                data(),
                lookup(&[("XBOCT_LOG_REQUEST_LOG_KEEP_DAYS", value)]),
            )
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
            let config =
                Config::from_lookup(data(), lookup(&[("XBOCT_LOG_BACKUP_DISABLED", value)]))
                    .unwrap();

            assert_eq!(config.backup.disabled, expected, "{value}");
        }
    }
}
