use std::fmt;
use std::io::{self, IsTerminal, stdin};
use std::sync::Arc;

use xboct_log_core::{AppError, Config, DataDir, InstanceRole, ProjectId};
use xboct_log_server::accounts::{AccountService, ExistingDatabaseProjects, OfflineAuthority};
use xboct_log_server::auth::{AuthRuntime, Password, Username};

use crate::args::{AppCommand, TokenCommand, User, UserCommand};

#[derive(Debug)]
enum UserError {
    App(AppError),
    ReadPassword(io::Error),
    PasswordMismatch,
}

impl fmt::Display for UserError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::App(error) => error.fmt(formatter),
            Self::ReadPassword(error) => write!(formatter, "cannot read the password: {error}"),
            Self::PasswordMismatch => formatter.write_str("the passwords do not match"),
        }
    }
}

impl From<AppError> for UserError {
    fn from(error: AppError) -> Self {
        Self::App(error)
    }
}

pub async fn run(options: User) -> Result<(), String> {
    let data = DataDir::new(options.data)?;
    let config = Config::from_env(data).map_err(|error| error.to_string())?;
    let projects = Arc::new(ExistingDatabaseProjects::new(&config.data));
    let runtime = AuthRuntime::open(&config, projects)
        .await
        .map_err(|error| error.to_string())?;
    let accounts = runtime.accounts();
    let authority = runtime.offline_authority();
    let result = execute(options.action, &accounts, &authority)
        .await
        .map_err(|error| error.to_string());
    runtime.close().await;
    result
}

async fn execute(
    action: UserCommand,
    accounts: &AccountService,
    authority: &OfflineAuthority,
) -> Result<(), UserError> {
    match action {
        UserCommand::List => {
            for account in accounts.list_accounts(authority).await? {
                let grants = account
                    .projects
                    .iter()
                    .map(|grant| format!("{}:{}", grant.project_id, grant.role))
                    .collect::<Vec<_>>()
                    .join(",");
                if grants.is_empty() {
                    println!("{} {}", account.username, account.role);
                } else {
                    println!("{} {} {grants}", account.username, account.role);
                }
            }
            Ok(())
        }
        UserCommand::Add { username, admin } => {
            let username = Username::parse(&username)?;
            let role = if admin {
                InstanceRole::Admin
            } else {
                InstanceRole::Member
            };
            let password = Password::new(read_password()?);
            let actor = accounts
                .create_user(authority, &username, password, role)
                .await?;
            println!("created {} as {role}", actor.name);
            Ok(())
        }
        UserCommand::Reset { username } => {
            let username = Username::parse(&username)?;
            let password = Password::new(read_password()?);
            accounts
                .reset_password(authority, &username, password)
                .await?;
            println!("password reset for {username}; sessions and sign-in attempts cleared");
            Ok(())
        }
        UserCommand::Grant {
            username,
            project_id,
            role,
        } => {
            let username = Username::parse(&username)?;
            let project_id = ProjectId::new(project_id);
            accounts
                .grant_project_role(authority, &username, &project_id, role)
                .await?;
            println!("granted {username} {role} on {project_id}");
            Ok(())
        }
        UserCommand::Revoke {
            username,
            project_id,
        } => {
            let username = Username::parse(&username)?;
            let project_id = ProjectId::new(project_id);
            accounts
                .remove_project_grant(authority, &username, &project_id)
                .await?;
            println!("revoked {username} on {project_id}");
            Ok(())
        }
        UserCommand::Promote { username } => {
            let username = Username::parse(&username)?;
            set_instance_role(accounts, authority, &username, InstanceRole::Admin).await?;
            Ok(())
        }
        UserCommand::Demote { username } => {
            let username = Username::parse(&username)?;
            set_instance_role(accounts, authority, &username, InstanceRole::Member).await?;
            Ok(())
        }
        UserCommand::Token { action } => match action {
            TokenCommand::Create { username, name } => {
                let username = Username::parse(&username)?;
                let issued = accounts
                    .create_user_token(authority, &username, &name)
                    .await?;
                println!("created token {} named {}", issued.id, issued.name);
                println!("{}", issued.token.expose());
                println!("store the token now; it will not be shown again");
                Ok(())
            }
            TokenCommand::List { username } => {
                let username = Username::parse(&username)?;
                for token in accounts.list_user_tokens(authority, &username).await? {
                    println!("{} {} {}", token.id, token.name, token.created_at);
                }
                Ok(())
            }
            TokenCommand::Revoke { token_id } => {
                accounts.revoke_user_token(authority, &token_id).await?;
                println!("revoked token {token_id}");
                Ok(())
            }
        },
        UserCommand::App { action } => match action {
            AppCommand::List { username } => {
                let username = Username::parse(&username)?;
                for app in accounts.list_connected_apps(authority, &username).await? {
                    println!(
                        "{} {} {} {} {}",
                        app.client_id,
                        app.client_name,
                        app.authorizations,
                        app.connected_at,
                        app.last_used_at
                    );
                }
                Ok(())
            }
            AppCommand::Revoke {
                username,
                client_id,
            } => {
                let username = Username::parse(&username)?;
                accounts
                    .revoke_connected_app(authority, &username, &client_id)
                    .await?;
                println!("disconnected {client_id} from {username}");
                Ok(())
            }
        },
    }
}

async fn set_instance_role(
    accounts: &AccountService,
    authority: &OfflineAuthority,
    username: &Username,
    role: InstanceRole,
) -> Result<(), AppError> {
    accounts
        .set_instance_role(authority, username, role)
        .await?;
    println!("{username} is now {role}");
    Ok(())
}

fn read_password() -> Result<String, UserError> {
    let password = if stdin().is_terminal() {
        rpassword::prompt_password("Password: ")
    } else {
        let mut line = String::new();
        stdin()
            .read_line(&mut line)
            .map(|_| line.trim_end_matches(['\r', '\n']).to_owned())
    }
    .map_err(UserError::ReadPassword)?;
    let confirmation = if stdin().is_terminal() {
        rpassword::prompt_password("Repeat password: ").map_err(UserError::ReadPassword)?
    } else {
        password.clone()
    };
    if password != confirmation {
        return Err(UserError::PasswordMismatch);
    }
    Ok(password)
}
