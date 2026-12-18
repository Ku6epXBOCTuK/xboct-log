use std::io::IsTerminal;

use xboct_log_core::{Config, DataDir, InstanceRole, Missing, ProjectId};
use xboct_log_server::auth::AuthStore;

use crate::args::{AppCommand, TokenCommand, User, UserCommand};

pub async fn run(options: User) -> Result<(), String> {
    let data = DataDir::new(options.data)?;
    let config = Config::from_env(data).map_err(|error| error.to_string())?;
    let store = AuthStore::open(config.data.auth_db(), &config)
        .await
        .map_err(|error| error.message().to_owned())?;

    let result = match options.action {
        UserCommand::List => match store.list_accounts().await {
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
        UserCommand::Add { username, admin } => {
            let role = if admin {
                InstanceRole::Admin
            } else {
                InstanceRole::Member
            };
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
        UserCommand::Reset { username } => {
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
        UserCommand::Grant {
            username,
            project_id,
            role,
        } => {
            let db_path = config.data.db();
            if !db_path.is_file() {
                Err(Missing::new(&ProjectId::new(project_id.as_str())).to_string())
            } else {
                match xboct_log_core::Db::open(&db_path).await {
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
        UserCommand::Revoke {
            username,
            project_id,
        } => match store.remove_project_grant(&username, &project_id).await {
            Ok(()) => {
                println!("revoked {username} on {project_id}");
                Ok(())
            }
            Err(error) => Err(error.message().to_owned()),
        },
        UserCommand::Promote { username } => {
            set_instance_role(&store, &username, InstanceRole::Admin).await
        }
        UserCommand::Demote { username } => {
            set_instance_role(&store, &username, InstanceRole::Member).await
        }
        UserCommand::Token { action } => match action {
            TokenCommand::Create { username, name } => {
                match store.create_user_token(&username, &name).await {
                    Ok(issued) => {
                        println!("created token {} named {}", issued.id, issued.name);
                        println!("{}", issued.token);
                        println!("store the token now; it will not be shown again");
                        Ok(())
                    }
                    Err(error) => Err(error.message().to_owned()),
                }
            }
            TokenCommand::List { username } => match store.list_user_tokens(&username).await {
                Ok(tokens) => {
                    for token in tokens {
                        println!("{} {} {}", token.id, token.name, token.created_at);
                    }
                    Ok(())
                }
                Err(error) => Err(error.message().to_owned()),
            },
            TokenCommand::Revoke { token_id } => match store.revoke_user_token(&token_id).await {
                Ok(()) => {
                    println!("revoked token {token_id}");
                    Ok(())
                }
                Err(error) => Err(error.message().to_owned()),
            },
        },
        UserCommand::App { action } => match action {
            AppCommand::List { username } => {
                match xboct_log_server::oauth::list_user_apps(&store, &username).await {
                    Ok(apps) => {
                        for app in apps {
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
                    Err(error) => Err(error.message().to_owned()),
                }
            }
            AppCommand::Revoke {
                username,
                client_id,
            } => {
                match xboct_log_server::oauth::revoke_user_app(&store, &username, &client_id).await
                {
                    Ok(()) => {
                        println!("disconnected {client_id} from {username}");
                        Ok(())
                    }
                    Err(error) => Err(error.message().to_owned()),
                }
            }
        },
    };
    store.close().await;
    result
}

async fn set_instance_role(
    store: &AuthStore,
    username: &str,
    role: InstanceRole,
) -> Result<(), String> {
    match store.set_instance_role(username, role).await {
        Ok(()) => {
            println!("{username} is now {role}");
            Ok(())
        }
        Err(error) => Err(error.message().to_owned()),
    }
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
