use super::*;

pub(super) fn parse_restore(
    args: &[String],
    env_port: Option<&str>,
    env_data: Option<&str>,
) -> Result<Invocation, String> {
    let argv = with_defaults(args, &[("--port", env_port), ("--data", env_data)]);
    let cli = match read(argv) {
        Ok(cli) => cli,
        Err(error) => return error.into_result(),
    };
    let Some(Command::Restore(restore)) = cli.command else {
        return Err("restore needs a command".to_string());
    };
    let action = match restore.action {
        None | Some(RestoreCommand::List) => RestoreAction::List,
        Some(RestoreCommand::Apply { source }) => RestoreAction::Apply { source },
    };
    let data = restore
        .data
        .ok_or_else(|| "--data <dir> or XBOCT_LOG_DATA is required".to_string())?;

    Ok(Invocation::Restore(Restore {
        action,
        data,
        port: restore.port,
    }))
}
