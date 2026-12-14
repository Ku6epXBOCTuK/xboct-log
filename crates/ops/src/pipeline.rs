use chrono::Local;
use serde_json::Value;
use xboct_log_core::{
    ActivitySource, AppError, CommandOutcome, Result, find_fresh, maybe_auto_backup,
    record_activity, store,
};

use crate::{Call, Ctx, Kind, Op, OpScope};

pub(crate) async fn execute<O: Op>(ctx: &Ctx, input: O::Input) -> Result<Value> {
    if O::KIND == Kind::Command && ctx.source == ActivitySource::Mcp {
        maybe_auto_backup(
            &ctx.db,
            &ctx.config.backup_dir,
            &ctx.config.backup,
            &ctx.auto_backup,
            Local::now(),
        )
        .await?;
    }

    let tx = if O::KIND == Kind::Command && O::SCOPE == OpScope::State {
        Some(ctx.db.begin().await?)
    } else {
        None
    };
    let mut call = Call::new(ctx, tx);
    let value = execute_in::<O>(&mut call, input).await?;
    let pending = if O::KIND == Kind::Command && O::SCOPE == OpScope::State {
        call.commit().await?
    } else {
        Vec::new()
    };
    for change in pending {
        ctx.events
            .publish_change(change.entity, change.op, change.source, change.client);
    }
    Ok(value)
}

pub(crate) async fn execute_in<O: Op>(call: &mut Call<'_>, input: O::Input) -> Result<Value> {
    let idempotency = O::idempotency_in(call, &input).await?;
    if O::KIND == Kind::Command
        && let Some(key) = &idempotency
    {
        let window = call.config.idempotency_window_secs;
        if let Some(response) = find_fresh(&mut *call, O::NAME, key, window, Local::now()).await? {
            return Ok(response);
        }
    }

    let change = O::run(call, input).await?;
    let value = serde_json::to_value(change.value())
        .map_err(|error| AppError::unexpected(error.to_string()))?;

    if O::KIND == Kind::Command
        && O::SCOPE == OpScope::State
        && let CommandOutcome::Change { effects, .. } = &change
    {
        let source = call.source;
        let client = call.client.clone();
        let actor = call.actor.clone();
        if !effects.is_empty() {
            record_activity(
                call.tx()?,
                source,
                O::NAME,
                effects,
                client.as_deref(),
                actor.as_ref(),
                Local::now(),
            )
            .await?;
        }
        if let Some(key) = &idempotency {
            store(call.tx()?, O::NAME, key, Local::now(), &value).await?;
        }
    }
    if let CommandOutcome::Change { entities, .. } = change {
        for entity in entities {
            call.stage_change(entity, O::NAME);
        }
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;
    use xboct_log_core::{Config, Db, Entity, Events, ProjectId, list_activity};

    use super::*;
    use crate::{CommandOutcome, EmptyInput, Op, effects};

    struct PlainCommand;
    struct ChangedCommand;

    impl Op for PlainCommand {
        const NAME: &'static str = "tags_create";
        const SUMMARY: &'static str = "";
        const KIND: Kind = Kind::Command;
        const MCP: bool = false;

        type Input = EmptyInput;
        type Output = EmptyInput;

        async fn run(
            _call: &mut Call<'_>,
            _input: Self::Input,
        ) -> Result<CommandOutcome<Self::Output>> {
            Ok(CommandOutcome::plain(EmptyInput {}))
        }
    }

    impl Op for ChangedCommand {
        const NAME: &'static str = "tags_create";
        const SUMMARY: &'static str = "";
        const KIND: Kind = Kind::Command;
        const MCP: bool = false;

        type Input = EmptyInput;
        type Output = EmptyInput;

        async fn run(
            call: &mut Call<'_>,
            _input: Self::Input,
        ) -> Result<CommandOutcome<Self::Output>> {
            let _tx = call.tx()?;
            Ok(CommandOutcome::changed(
                EmptyInput {},
                vec![effects::project(
                    ProjectId::new("test"),
                    vec!["name".to_owned()],
                    vec![json!("changed")],
                )],
                vec![Entity::Projects],
            ))
        }
    }

    async fn context() -> Ctx {
        let db = Db::open(":memory:").await.unwrap();
        db.migrate().await.unwrap();
        let config =
            Config::from_lookup(|name| (name == "XBOCT_LOG_DB").then(|| ":memory:".to_string()))
                .expect("config");
        Ctx::new(Arc::new(db), Arc::new(Events::new()), Arc::new(config))
    }

    #[tokio::test]
    async fn empty_effects_are_not_recorded_or_published() {
        let ctx = context().await;
        let mut events = ctx.events.subscribe();

        execute::<PlainCommand>(&ctx, EmptyInput {}).await.unwrap();

        assert_eq!(
            list_activity(&ctx.db, "project", "test", None, None)
                .await
                .unwrap()
                .total,
            0
        );
        assert!(events.try_recv().is_err());
    }

    #[tokio::test]
    async fn typed_effects_are_recorded_and_published() {
        let ctx = context().await;
        let mut events = ctx.events.subscribe();

        execute::<ChangedCommand>(&ctx, EmptyInput {})
            .await
            .unwrap();

        assert_eq!(
            list_activity(&ctx.db, "project", "test", None, None)
                .await
                .unwrap()
                .total,
            1
        );
        assert!(events.try_recv().is_ok());
    }
}
