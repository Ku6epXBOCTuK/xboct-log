use super::*;

const USAGE: &str = "usage: xboct-log user list|add <name> [--admin]|reset <name>|promote <name>|demote <name>|grant <name> <project_id> <read|write>|revoke <name> <project_id>|token create <name> --name <label>|token list <name>|token revoke <token_id> [--data <dir>]";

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
            "add" => {
                let name = args
                    .get(index + 1)
                    .filter(|value| !value.starts_with('-'))
                    .ok_or_else(|| format!("add needs a username\n{USAGE}"))?;
                let admin = args.get(index + 2).is_some_and(|value| value == "--admin");
                action = Some(UserAction::Add {
                    username: name.clone(),
                    role: if admin {
                        InstanceRole::Admin
                    } else {
                        InstanceRole::Member
                    },
                });
                index += if admin { 2 } else { 1 };
            }
            "reset" => {
                let name = args
                    .get(index + 1)
                    .filter(|value| !value.starts_with('-'))
                    .ok_or_else(|| format!("reset needs a username\n{USAGE}"))?;
                action = Some(UserAction::Reset {
                    username: name.clone(),
                });
                index += 1;
            }
            "promote" | "demote" => {
                let name = args
                    .get(index + 1)
                    .filter(|value| !value.starts_with('-'))
                    .ok_or_else(|| format!("{argument} needs a username\n{USAGE}"))?;
                action = Some(UserAction::SetRole {
                    username: name.clone(),
                    role: if argument == "promote" {
                        InstanceRole::Admin
                    } else {
                        InstanceRole::Member
                    },
                });
                index += 1;
            }
            "grant" => {
                let name = args.get(index + 1).ok_or_else(|| {
                    format!("grant needs a username, project_id and role\n{USAGE}")
                })?;
                let project = args.get(index + 2).ok_or_else(|| {
                    format!("grant needs a username, project_id and role\n{USAGE}")
                })?;
                let role = args.get(index + 3).ok_or_else(|| {
                    format!("grant needs a username, project_id and role\n{USAGE}")
                })?;
                let role = ProjectRole::try_from(role.as_str())
                    .map_err(|error| format!("{error}\n{USAGE}"))?;
                action = Some(UserAction::Grant {
                    username: name.clone(),
                    project_id: project.clone(),
                    role,
                });
                index += 3;
            }
            "revoke" => {
                let name = args
                    .get(index + 1)
                    .ok_or_else(|| format!("revoke needs a username and project_id\n{USAGE}"))?;
                let project = args
                    .get(index + 2)
                    .ok_or_else(|| format!("revoke needs a username and project_id\n{USAGE}"))?;
                action = Some(UserAction::Revoke {
                    username: name.clone(),
                    project_id: project.clone(),
                });
                index += 2;
            }
            "token" => {
                let action_name = args
                    .get(index + 1)
                    .filter(|value| !value.starts_with('-'))
                    .ok_or_else(|| format!("token needs create, list or revoke\n{USAGE}"))?;
                let target = args
                    .get(index + 2)
                    .filter(|value| !value.starts_with('-'))
                    .ok_or_else(|| format!("token {action_name} needs an argument\n{USAGE}"))?;
                match action_name.as_str() {
                    "create" => {
                        let flag = args
                            .get(index + 3)
                            .ok_or_else(|| format!("token create needs --name <label>\n{USAGE}"))?;
                        let (name, consumed) = if flag == "--name" {
                            let name = args
                                .get(index + 4)
                                .filter(|value| !value.is_empty())
                                .ok_or_else(|| format!("--name needs a label\n{USAGE}"))?;
                            (name.clone(), 4)
                        } else if let Some(name) = flag.strip_prefix("--name=") {
                            if name.is_empty() {
                                return Err(format!("--name needs a label\n{USAGE}"));
                            }
                            (name.to_owned(), 3)
                        } else {
                            return Err(format!("token create needs --name <label>\n{USAGE}"));
                        };
                        action = Some(UserAction::TokenCreate {
                            username: target.clone(),
                            name,
                        });
                        index += consumed;
                    }
                    "list" => {
                        action = Some(UserAction::TokenList {
                            username: target.clone(),
                        });
                        index += 2;
                    }
                    "revoke" => {
                        action = Some(UserAction::TokenRevoke {
                            token_id: target.clone(),
                        });
                        index += 2;
                    }
                    _ => {
                        return Err(format!("token needs create, list or revoke\n{USAGE}"));
                    }
                }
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
    let data =
        data.ok_or_else(|| format!("--data <dir> or XBOCT_LOG_DATA is required\n{USAGE}"))?;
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
                    username: "alice".to_string(),
                    role: InstanceRole::Member,
                },
                data: PathBuf::from("C:/data"),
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
                data: PathBuf::from("C:/data"),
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

    #[test]
    fn parses_roles_into_enums() {
        let invocation = parse_user(
            &strings(&["user", "add", "alice", "--admin", "--data", "C:/data"]),
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            invocation,
            Invocation::User(User {
                action: UserAction::Add {
                    username: "alice".to_string(),
                    role: InstanceRole::Admin,
                },
                data: PathBuf::from("C:/data"),
            })
        );
        let invocation = parse_user(
            &strings(&["user", "grant", "bob", "ALP", "write", "--data", "C:/data"]),
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            invocation,
            Invocation::User(User {
                action: UserAction::Grant {
                    username: "bob".to_string(),
                    project_id: "ALP".to_string(),
                    role: ProjectRole::Write,
                },
                data: PathBuf::from("C:/data"),
            })
        );
        let error = parse_user(
            &strings(&["user", "grant", "bob", "ALP", "owner", "--data", "C:/data"]),
            None,
            None,
        )
        .unwrap_err();
        assert!(error.contains("role must be read or write"), "{error}");
    }

    #[test]
    fn parses_token_commands() {
        let invocation = parse_user(
            &strings(&[
                "user", "token", "create", "alice", "--name", "CI agent", "--data", "C:/data",
            ]),
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            invocation,
            Invocation::User(User {
                action: UserAction::TokenCreate {
                    username: "alice".to_string(),
                    name: "CI agent".to_string(),
                },
                data: PathBuf::from("C:/data"),
            })
        );
        let invocation = parse_user(
            &strings(&["user", "token", "list", "alice", "--data", "C:/data"]),
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            invocation,
            Invocation::User(User {
                action: UserAction::TokenList {
                    username: "alice".to_string(),
                },
                data: PathBuf::from("C:/data"),
            })
        );
        let invocation = parse_user(
            &strings(&["user", "token", "revoke", "abc123", "--data", "C:/data"]),
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            invocation,
            Invocation::User(User {
                action: UserAction::TokenRevoke {
                    token_id: "abc123".to_string(),
                },
                data: PathBuf::from("C:/data"),
            })
        );
        let error = parse_user(
            &strings(&["user", "token", "create", "alice", "--data", "C:/data"]),
            None,
            None,
        )
        .unwrap_err();
        assert!(error.contains("--name <label>"), "{error}");
    }
}
