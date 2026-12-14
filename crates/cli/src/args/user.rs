use super::*;

const USAGE: &str = "usage: xboct-log user list|add <name>|reset <name> [--data <dir>]";

pub(super) fn parse_user(
    args: &[String],
    _env_port: Option<&str>,
    env_data: Option<&str>,
) -> Result<Invocation, String> {
    let mut action: Option<UserAction> = None;
    let mut data = env_data.map(PathBuf::from);
    let mut index = 1;
    while index < args.len() {
        let argument = args[index].as_str();
        match argument {
            "list" => action = Some(UserAction::List),
            "add" | "reset" => {
                let name = args
                    .get(index + 1)
                    .filter(|value| !value.starts_with('-'))
                    .ok_or_else(|| format!("{argument} needs a username\n{USAGE}"))?;
                action = Some(if argument == "add" {
                    UserAction::Add {
                        username: name.clone(),
                    }
                } else {
                    UserAction::Reset {
                        username: name.clone(),
                    }
                });
                index += 1;
            }
            "--data" => {
                data = Some(PathBuf::from(value_after(args, &mut index, "--data")?));
            }
            "--help" | "-h" => return Ok(Invocation::Help(format!("{USAGE}\n"))),
            _ if argument.starts_with("--data=") => {
                data = Some(PathBuf::from(argument.trim_start_matches("--data=")));
            }
            _ => return Err(format!("unknown argument: {argument}\n{USAGE}")),
        }
        index += 1;
    }
    let action = action.ok_or_else(|| format!("user needs a command\n{USAGE}"))?;
    if data.is_none() {
        return Err(format!(
            "--data <dir> or XBOCT_LOG_DATA is required\n{USAGE}"
        ));
    }
    Ok(Invocation::User(User { action, data }))
}

fn value_after<'a>(args: &'a [String], index: &mut usize, flag: &str) -> Result<&'a str, String> {
    *index += 1;
    args.get(*index)
        .map(String::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("{flag} needs a directory\n{USAGE}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn parses_a_user_command_without_a_password() {
        let invocation = parse_user(
            &strings(&["user", "add", "alice", "--data", "C:/data"]),
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            invocation,
            Invocation::User(User {
                action: UserAction::Add {
                    username: "alice".to_string()
                },
                data: Some(PathBuf::from("C:/data")),
            })
        );
    }

    #[test]
    fn uses_the_data_from_the_environment() {
        let invocation = parse_user(&strings(&["user", "list"]), None, Some("C:/data")).unwrap();
        assert_eq!(
            invocation,
            Invocation::User(User {
                action: UserAction::List,
                data: Some(PathBuf::from("C:/data")),
            })
        );
    }

    #[test]
    fn requires_a_username_and_a_data_folder() {
        let error = parse_user(&strings(&["user", "add"]), None, None).unwrap_err();
        assert!(error.contains("needs a username"), "{error}");
        let error = parse_user(&strings(&["user", "reset", "bob"]), None, None).unwrap_err();
        assert!(error.contains("--data"), "{error}");
    }
}
