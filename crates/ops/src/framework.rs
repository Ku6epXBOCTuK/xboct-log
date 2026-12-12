use std::{future::Future, sync::Arc};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use xboct_log_core::{
    ActivityEntry, ActivitySource, AppError, AutoBackup, Config, Db, Entity, Events,
    IdempotencyKey, NewTask, Overlay, Result, ToolDoc, fingerprint, prepare_task,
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
    ctx: &Ctx,
    items: &[NewTask],
    force: bool,
) -> Result<Option<IdempotencyKey>> {
    let mut prepared = Vec::with_capacity(items.len());
    for item in items {
        let Ok(task) = prepare_task(&ctx.db, item.clone()).await else {
            return Ok(None);
        };
        prepared.push(task);
    }
    key_for::<O>(json!({ "items": prepared }), force).await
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
    pub mcp: bool,
    pub webhook: bool,
    pub lazy: bool,
    pub doc: ToolDoc,
}

#[derive(Debug)]
pub struct Change<T> {
    pub value: T,
    pub activity: Vec<ActivityEntry>,
    pub entities: Vec<Entity>,
}

impl<T> Change<T> {
    pub fn plain(value: T) -> Self {
        Self {
            value,
            activity: Vec::new(),
            entities: Vec::new(),
        }
    }

    pub fn changed(value: T, activity: Vec<ActivityEntry>, entities: Vec<Entity>) -> Self {
        Self {
            value,
            activity,
            entities,
        }
    }
}

pub struct Ctx {
    pub db: Arc<Db>,
    pub events: Arc<Events>,
    pub config: Arc<Config>,
    pub auto_backup: Arc<AutoBackup>,
    pub source: ActivitySource,
    pub client: Option<String>,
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
}

pub async fn plain<F, T>(future: F) -> Result<Change<T>>
where
    F: Future<Output = Result<T>> + Send,
    T: Send,
{
    Ok(Change::plain(future.await?))
}

pub async fn change<F, T, E>(future: F, effects: E) -> Result<Change<T>>
where
    F: Future<Output = Result<T>> + Send,
    T: Send,
    E: FnOnce(T) -> Result<Change<T>> + Send,
{
    effects(future.await?)
}

pub async fn no_idempotency() -> Result<Option<IdempotencyKey>> {
    Ok(None)
}

pub(crate) fn merge_patch<P: Overlay>(flat: P, patch: Option<P>) -> P {
    match patch {
        Some(top) => flat.overlay(top),
        None => flat,
    }
}

pub trait Op {
    const NAME: &'static str;
    const SUMMARY: &'static str;
    const KIND: Kind;
    const MCP: bool;
    const WEBHOOK: bool = false;
    const LAZY: bool = false;

    type Input: DeserializeOwned + Send + JsonSchema;
    type Output: Serialize + Send + JsonSchema;

    fn idempotency(
        ctx: &Ctx,
        input: &Self::Input,
    ) -> impl Future<Output = Result<Option<IdempotencyKey>>> + Send {
        let _ = (ctx, input);
        no_idempotency()
    }

    fn run(
        ctx: &Ctx,
        input: Self::Input,
    ) -> impl Future<Output = Result<Change<Self::Output>>> + Send;
}
