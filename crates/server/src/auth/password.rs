use std::{fmt, sync::Arc};

use argon2::{Argon2, PasswordHash, PasswordHasher as _, PasswordVerifier};
use tokio::sync::Semaphore;
use xboct_log_core::{AppError, Result};

const PASSWORD_MIN_LENGTH: usize = 12;

// NOTE: unknown users verify this hash so their work matches a wrong password.
const DUMMY_PASSWORD: &str = "xboct-log dummy password";

#[derive(Clone, PartialEq, Eq)]
pub struct Password(String);

impl Password {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    fn into_inner(self) -> String {
        self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Password([redacted])")
    }
}

pub(crate) fn dummy_password() -> Password {
    Password::new(DUMMY_PASSWORD)
}

pub(crate) fn validate_password(password: &Password) -> Result<()> {
    if password.0.chars().count() < PASSWORD_MIN_LENGTH {
        return Err(AppError::validation(format!(
            "password must be at least {PASSWORD_MIN_LENGTH} characters"
        )));
    }
    if password.0.len() > 4096 {
        return Err(AppError::validation("password is too long"));
    }
    Ok(())
}

#[derive(Clone)]
pub(crate) struct PasswordHasher {
    permits: Arc<Semaphore>,
}

impl PasswordHasher {
    pub(crate) fn new() -> Self {
        let permits = std::thread::available_parallelism()
            .map(|value| value.get())
            .unwrap_or(1);
        Self {
            permits: Arc::new(Semaphore::new(permits)),
        }
    }

    pub(crate) async fn hash(&self, password: Password) -> Result<String> {
        let permit = self.acquire().await?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            Argon2::default()
                .hash_password(password.into_inner().as_bytes())
                .map(|hash| hash.to_string())
                .map_err(|error| AppError::unexpected(format!("cannot hash password: {error}")))
        })
        .await
        .map_err(password_task_failed)?
    }

    pub(crate) async fn verify(&self, password: Password, encoded: String) -> Result<bool> {
        let permit = self.acquire().await?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let parsed = PasswordHash::new(&encoded)
                .map_err(|error| AppError::unexpected(format!("invalid password hash: {error}")))?;
            Ok(Argon2::default()
                .verify_password(password.into_inner().as_bytes(), &parsed)
                .is_ok())
        })
        .await
        .map_err(password_task_failed)?
    }

    async fn acquire(&self) -> Result<tokio::sync::OwnedSemaphorePermit> {
        self.permits.clone().acquire_owned().await.map_err(|error| {
            AppError::unexpected(format!("password hashing is unavailable: {error}"))
        })
    }
}

fn password_task_failed(error: tokio::task::JoinError) -> AppError {
    AppError::unexpected(format!("password task failed: {error}"))
}
