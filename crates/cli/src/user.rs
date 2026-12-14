use std::io::IsTerminal;

use xboct_log_core::Config;
use xboct_log_server::auth::AuthStore;

use crate::{
    args::{APP_NAME, User, UserAction},
    instance::Instance,
};

pub async fn run(options: User) -> Result<(), String> {
    let data = options
        .data
        .ok_or_else(|| "--data <dir> or XBOCT_LOG_DATA is required".to_string())?;
    if Instance::read(&data.join("instance.json")).is_some() {
        return Err(format!(
            "the server is running in {}; stop it before changing users",
            data.display()
        ));
    }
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
        UserAction::List => match store.list_users().await {
            Ok(users) => {
                for name in users {
                    println!("{name}");
                }
                Ok(())
            }
            Err(error) => Err(error.message().to_owned()),
        },
        UserAction::Add { username } => {
            let password = read_password()?;
            match store.create_user(&username, &password).await {
                Ok(actor) => {
                    println!("created {}", actor.name);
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
