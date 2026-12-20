use std::sync::Arc;

use xboct_log_core::{Config, Result};

use super::accounts::{AccountService, OfflineAuthority, ProjectCatalog};
use super::repository::AuthRepository;
use super::store::AuthService;

pub struct AuthRuntime {
    auth: Arc<AuthService>,
    accounts: Arc<AccountService>,
}

impl AuthRuntime {
    pub async fn open(config: &Config, projects: Arc<dyn ProjectCatalog>) -> Result<Self> {
        let repo = Arc::new(AuthRepository::open(config.data.auth_db(), config).await?);
        let auth = Arc::new(AuthService::new(repo));
        let accounts = Arc::new(AccountService::new(
            auth.clone(),
            projects,
            config.password_min_length,
        ));
        Ok(Self { auth, accounts })
    }

    pub fn auth(&self) -> Arc<AuthService> {
        self.auth.clone()
    }

    pub fn accounts(&self) -> Arc<AccountService> {
        self.accounts.clone()
    }

    pub fn offline_authority(&self) -> OfflineAuthority {
        OfflineAuthority::new()
    }

    pub async fn close(&self) {
        self.auth.close().await;
    }
}
