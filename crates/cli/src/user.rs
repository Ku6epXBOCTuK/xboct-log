use std::io::IsTerminal;

use xboct_log_core::{Config, Missing, ProjectId};
use xboct_log_server::auth::AuthStore;

use crate::args::{APP_NAME, User, UserAction};

pub async fn run(options: User) -> Result<(), String> {
    let data = options
        .data
        .ok_or_else(|| "--data <dir> or XBOCT_LOG_DATA is required".to_string())?;
    let db_path = data.join(format!("{APP_NAME}.db"));
    let config = Config::from_lookup(|name| match name {
        "XBOCT_LOG_DB" => Some(db_path.to_string_lossy().into_owned()),
        _ => std::env::var(name).ok().filter(|value| !value.is_empty()),
    })
    .map_err(|error| error.to_string())?;
    let store = AuthStore::open(config.auth_db_path(), &config)
        .await
        .map_err(|error| error.message().to_owned())?;

    let result = match options.action {
        UserAction::List => match store.list_accounts().await {
            Ok(accounts) => {
                for account in accounts {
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
            Err(error) => Err(error.message().to_owned()),
        },
        UserAction::Add { username, role } => {
            let password = read_password()?;
            match store
                .create_user_with_role(&username, &password, role)
                .await
            {
                Ok(actor) => {
                    println!("created {} as {role}", actor.name);
                    Ok(())
                }
                Err(error) => Err(error.message().to_owned()),
            }
        }
        UserAction::Reset { username } => {
            let password = read_password()?;
            match store.reset_password(&username, &password).await {
                Ok(()) => match store.clear_login_attempts(&username).await {
                    Ok(()) => {
                        println!(
                            "password reset for {username}; sessions and sign-in attempts cleared"
                        );
                        Ok(())
                    }
                    Err(error) => Err(error.message().to_owned()),
                },
                Err(error) => Err(error.message().to_owned()),
            }
        }
        UserAction::Grant {
            username,
            project_id,
            role,
        } => {
            if !config.db_path.is_file() {
                Err(Missing::new(&ProjectId::new(project_id.as_str())).to_string())
            } else {
                match xboct_log_core::Db::open(&config.db_path).await {
                    Ok(core_db) => {
                        let result = match xboct_log_server::accounts::grant_project_role(
                            &store,
                            &core_db,
                            &username,
                            &project_id,
                            role,
                        )
                        .await
                        {
                            Ok(()) => {
                                println!("granted {username} {role} on {project_id}");
                                Ok(())
                            }
                            Err(error) => Err(error.message().to_owned()),
                        };
                        core_db.close().await;
                        result
                    }
                    Err(error) => Err(error.to_string()),
                }
            }
        }
        UserAction::Revoke {
            username,
            project_id,
        } => match store.remove_project_grant(&username, &project_id).await {
            Ok(()) => {
                println!("revoked {username} on {project_id}");
                Ok(())
            }
            Err(error) => Err(error.message().to_owned()),
        },
        UserAction::SetRole { username, role } => {
            match store.set_instance_role(&username, role).await {
                Ok(()) => {
                    println!("{username} is now {role}");
                    Ok(())
                }
                Err(error) => Err(error.message().to_owned()),
            }
        }
    };
    store.close().await;
    result
}

fn read_password() -> Result<String, String> {
    let password = if std::io::stdin().is_terminal() {
        rpassword::prompt_password("Password: ")
    } else {
        rpassword::read_password()
    }
    .map_err(|error| format!("cannot read the password: {error}"))?;
    let confirmation = if std::io::stdin().is_terminal() {
        rpassword::prompt_password("Repeat password: ")
            .map_err(|error| format!("cannot read the password: {error}"))?
    } else {
        password.clone()
    };
    if password != confirmation {
        return Err("the passwords do not match".to_string());
    }
    Ok(password)
}
