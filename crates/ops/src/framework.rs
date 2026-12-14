use std::{future::Future, ops::Deref, sync::Arc};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
pub use xboct_log_core::CommandOutcome;

use xboct_log_core::{
    ActivityEntry, ActivitySource, Actor, AppError, AutoBackup, Config, ConnRef, Db, Entity,
    Events, IdempotencyKey, IntoEffects, NewTask, Result, Sql, ToolDoc, Tx, fingerprint,
    prepare_task,
};

pub fn schema_of<T: JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap_or(Value::Null)
}

pub async fn key_for<O: Op + ?Sized>(
    canonical: Value,
    force: bool,
) -> Result<Option<IdempotencyKey>> {
    Ok(Some(IdempotencyKey {
        fingerprint: fingerprint(O::NAME, &canonical),
        force,
    }))
}

pub async fn key_for_input<O, T>(input: &T, force: bool) -> Result<Option<IdempotencyKey>>
where
    O: Op + ?Sized,
    T: Serialize,
{
    let canonical =
        serde_json::to_value(input).map_err(|error| AppError::unexpected(error.to_string()))?;
    key_for::<O>(canonical, force).await
}

pub async fn key_for_prepared<O: Op + ?Sized>(
    mut sql: impl Sql + Send,
    items: &[NewTask],
    force: bool,
) -> Result<Option<IdempotencyKey>> {
    let mut prepared = Vec::with_capacity(items.len());
    for item in items {
        let Ok(task) = prepare_task(&mut sql, item).await else {
            return Ok(None);
        };
        prepared.push(task);
    }
    let extras = items
        .iter()
        .filter(|item| !item.attachments.is_empty() || !item.links.is_empty())
        .map(|item| json!({ "attachments": item.attachments, "links": item.links }))
        .collect::<Vec<_>>();
    let canonical = if extras.is_empty() {
        json!({ "items": prepared })
    } else {
        json!({ "items": prepared, "extras": extras })
    };
    key_for::<O>(canonical, force).await
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct EmptyInput {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Items<T> {
    pub items: Vec<T>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Query,
    Command,
}

#[derive(Debug, Clone)]
pub struct OpInfo {
    pub name: &'static str,
    pub kind: Kind,
    pub scope: OpScope,
    pub mcp: bool,
    pub webhook: bool,
    pub lazy: bool,
    pub doc: ToolDoc,
}

pub struct Ctx {
    pub db: Arc<Db>,
    pub events: Arc<Events>,
    pub config: Arc<Config>,
    pub auto_backup: Arc<AutoBackup>,
    pub source: ActivitySource,
    pub client: Option<String>,
    pub actor: Option<Actor>,
    pub instance_id: String,
}

impl Ctx {
    pub fn new(db: Arc<Db>, events: Arc<Events>, config: Arc<Config>) -> Self {
        Self {
            db,
            events,
            config,
            auto_backup: Arc::new(AutoBackup::new()),
            source: ActivitySource::Ui,
            client: None,
            actor: None,
            instance_id: String::new(),
        }
    }

    pub fn with_source(mut self, source: ActivitySource) -> Self {
        self.source = source;
        self
    }

    pub fn with_instance_id(mut self, instance_id: String) -> Self {
        self.instance_id = instance_id;
        self
    }

    pub fn with_client(mut self, client: Option<String>) -> Self {
        self.client = client;
        self
    }

    pub fn with_actor(mut self, actor: Option<Actor>) -> Self {
        self.actor = actor;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpScope {
    State,
    External,
}

#[derive(Debug)]
pub(crate) struct PendingChange {
    pub(crate) entity: Entity,
    pub(crate) op: &'static str,
    pub(crate) source: ActivitySource,
    pub(crate) client: Option<String>,
}

pub struct Call<'a> {
    base: &'a Ctx,
    tx: Option<Tx>,
    pending: Vec<PendingChange>,
}

impl<'a> Call<'a> {
    pub fn new(base: &'a Ctx, tx: Option<Tx>) -> Self {
        Self {
            base,
            tx,
            pending: Vec::new(),
        }
    }

    pub fn tx(&mut self) -> Result<&mut Tx> {
        self.tx
            .as_mut()
            .ok_or_else(|| AppError::unexpected("the operation has no transaction"))
    }

    pub(crate) fn stage_change(&mut self, entity: Entity, op: &'static str) {
        self.pending.push(PendingChange {
            entity,
            op,
            source: self.base.source,
            client: self.base.client.clone(),
        });
    }

    pub(crate) async fn commit(mut self) -> Result<Vec<PendingChange>> {
        self.tx
            .take()
            .ok_or_else(|| AppError::unexpected("the operation has no transaction"))?
            .commit()
            .await?;
        Ok(self.pending)
    }

    pub(crate) async fn rollback(&mut self) -> Result<()> {
        self.tx
            .take()
            .ok_or_else(|| AppError::unexpected("the operation has no transaction"))?
            .rollback()
            .await
    }
}

impl Deref for Call<'_> {
    type Target = Ctx;

    fn deref(&self) -> &Self::Target {
        self.base
    }
}

impl Sql for Call<'_> {
    async fn conn(&mut self) -> xboct_log_core::Result<ConnRef<'_>> {
        match &mut self.tx {
            Some(tx) => Ok(ConnRef::Tx(tx)),
            None => Ok(ConnRef::Pool(self.base.db.pool().acquire().await?)),
        }
    }
}

pub async fn plain<F, T>(future: F) -> Result<CommandOutcome<T>>
where
    F: Future<Output = Result<T>> + Send,
    T: Send,
{
    Ok(CommandOutcome::plain(future.await?))
}

pub async fn change<F, T>(future: F, entity: Entity) -> Result<CommandOutcome<T>>
where
    F: Future<Output = Result<T>> + Send,
    T: Send + IntoEffects,
{
    let value = future.await?;
    let effects = value.effects();
    Ok(CommandOutcome::entity(value, effects, entity))
}

pub async fn change_with<F, T, E>(future: F, effects: E) -> Result<CommandOutcome<T>>
where
    F: Future<Output = Result<T>> + Send,
    T: Send,
    E: FnOnce(&T) -> (Vec<ActivityEntry>, Vec<Entity>) + Send,
{
    let value = future.await?;
    let (entries, entities) = effects(&value);
    Ok(CommandOutcome::changed(value, entries, entities))
}

pub async fn no_idempotency() -> Result<Option<IdempotencyKey>> {
    Ok(None)
}

// NOTE: serde ignores deny_unknown_fields on a flattened field, so the outer
// struct must deny unknown keys to reject typos in flat patch fields.
macro_rules! update_input {
    (
        pub struct $name:ident {
            $(#[$id_meta:meta])*
            $id:ident : $id_ty:ty;
            $patch:ty $(, $extra:ident : $extra_ty:ty)* $(,)?
        }
    ) => {
        #[derive(Debug, Deserialize, JsonSchema)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $(#[$id_meta])*
            pub $id: $id_ty,
            #[schemars(description = "Fields here override flat fields with the same name.")]
            #[serde(default)]
            pub patch: Option<$patch>,
            #[serde(flatten)]
            pub flat: $patch,
            $(pub $extra: $extra_ty,)*
        }

        impl $name {
            pub(crate) fn into_parts(self) -> ($id_ty, $patch, $($extra_ty,)*) {
                let Self { $id, patch, flat, $($extra,)* } = self;
                let patch = match patch {
                    Some(top) => <$patch as xboct_log_core::Overlay>::overlay(flat, top),
                    None => flat,
                };
                ($id, patch, $($extra,)*)
            }
        }
    };
}
pub(crate) use update_input;

pub trait Op {
    const NAME: &'static str;
    const SUMMARY: &'static str;
    const KIND: Kind;
    const MCP: bool;
    const WEBHOOK: bool = false;
    const LAZY: bool = false;
    const SCOPE: OpScope = OpScope::State;

    type Input: DeserializeOwned + Send + JsonSchema;
    type Output: Serialize + Send + JsonSchema;

    fn idempotency(
        ctx: &Ctx,
        input: &Self::Input,
    ) -> impl Future<Output = Result<Option<IdempotencyKey>>> + Send {
        let _ = (ctx, input);
        no_idempotency()
    }

    fn idempotency_in(
        call: &mut Call<'_>,
        input: &Self::Input,
    ) -> impl Future<Output = Result<Option<IdempotencyKey>>> + Send {
        Self::idempotency(call, input)
    }

    fn run(
        call: &mut Call<'_>,
        input: Self::Input,
    ) -> impl Future<Output = Result<CommandOutcome<Self::Output>>> + Send;
}
