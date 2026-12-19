use std::fmt;

use xboct_log_core::{AuthError, MissingEntity, Result};

const USERNAME_MAX_LENGTH: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Username(String);

impl Username {
    pub fn parse(value: &str) -> Result<Self> {
        let name = value.trim();
        if name.is_empty() || name.chars().count() > USERNAME_MAX_LENGTH {
            return Err(AuthError::UsernameLength {
                max: USERNAME_MAX_LENGTH,
            }
            .into());
        }
        if name.chars().any(|character| character.is_control()) {
            return Err(AuthError::UsernameControl.into());
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Username {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl MissingEntity for Username {
    const ENTITY: &'static str = "user";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_and_keeps_the_spelling() {
        let username = Username::parse("  Alice  ").unwrap();
        assert_eq!(username.as_str(), "Alice");
        assert_eq!(username.to_string(), "Alice");
    }

    #[test]
    fn rejects_empty_long_and_control_usernames() {
        assert!(Username::parse("   ").is_err());
        assert!(Username::parse(&"a".repeat(USERNAME_MAX_LENGTH + 1)).is_err());
        assert!(Username::parse("bad\tname").is_err());
        assert!(Username::parse("bad\nname").is_err());
    }
}
