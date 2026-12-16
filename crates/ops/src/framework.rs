use std::{future::Future, ops::Deref, sync::Arc};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
pub use xboct_log_core::CommandOutcome;

use xboct_log_core::{
    Access, ActivityEntry, AppError, AutoBackup, Config, ConnRef, Db, Entity, Events,
    IdempotencyKey, IntoEffects, NewTask, ReadScope, RequestMeta, Result, Sql, ToolDoc, Tx,
    fingerprint, prepare_task,
};

pub fn schema_of<T: JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap_or(Value::Null)
}

async fn key_for_fingerprint<O: Op + ?Sized>(
    access_fingerprint: &str,
    canonical: Value,
    force: bool,
) -> Result<Option<IdempotencyKey>> {
    let canonical = json!({
        "access": access_fingerprint,
        "input": canonical,
    });
    Ok(Some(IdempotencyKey {
        fingerprint: fingerprint(O::NAME, &canonical),
        force,
    }))
}

pub async fn key_for<O: Op + ?Sized>(
    access: &Access,
    canonical: Value,
    force: bool,
) -> Result<Option<IdempotencyKey>> {
    key_for_fingerprint::<O>(&access.access_fingerprint(), canonical, force).await
}

pub async fn key_for_input<O, T>(
    ctx: &Ctx,
    input: &T,
    force: bool,
) -> Result<Option<IdempotencyKey>>
where
    O: Op + ?Sized,
    T: Serialize,
{
    let canonical =
        serde_json::to_value(input).map_err(|error| AppError::unexpected(error.to_string()))?;
    key_for::<O>(&ctx.access, canonical, force).await
}

pub async fn key_for_prepared<O: Op + ?Sized>(
    call: &mut Call<'_>,
    items: &[NewTask],
    force: bool,
) -> Result<Option<IdempotencyKey>> {
    let access_fingerprint = call.access.access_fingerprint();
    let mut prepared = Vec::with_capacity(items.len());
    for item in items {
        let Ok(task) = prepare_task(&mut *call, item).await else {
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
    key_for_fingerprint::<O>(&access_fingerprint, canonical, force).await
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
    pub access: OpAccess,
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
    pub access: Access,
    pub meta: RequestMeta,
}

impl Ctx {
    pub fn new(
        db: Arc<Db>,
        events: Arc<Events>,
        config: Arc<Config>,
        access: Access,
        meta: RequestMeta,
    ) -> Self {
        Self {
            db,
            events,
            config,
            auto_backup: Arc::new(AutoBackup::new()),
            access,
            meta,
        }
    }

    pub fn read_scope(&self) -> ReadScope {
        self.access.read_scope()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpScope {
    State,
    External,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpAccess {
    Authenticated,
    Writer,
    Admin,
}

pub(crate) fn check_access(access: &Access, required: OpAccess) -> Result<()> {
    match required {
        OpAccess::Authenticated => Ok(()),
        OpAccess::Writer => access.dictionary_write(),
        OpAccess::Admin => access.require_admin(),
    }
}

#[derive(Debug)]
pub(crate) struct PendingChange {
    pub(crate) entity: Entity,
    pub(crate) op: &'static str,
    pub(crate) meta: RequestMeta,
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

    pub(crate) async fn authorize_task_write(
        &mut self,
        key: &xboct_log_core::TaskKey,
    ) -> Result<()> {
        let resolved = xboct_log_core::resolve_task_id(&mut *self, key).await?;
        let project = xboct_log_core::project_of_task(&mut *self, &resolved)
            .await?
            .ok_or_else(|| AppError::not_found(format!("task {key} not found")))?;
        let access = self.access.clone();
        access.check_write(project.as_str(), || {
            AppError::not_found(format!("task {key} not found"))
        })
    }

    pub(crate) async fn authorize_task_write_any(
        &mut self,
        key: &xboct_log_core::TaskKey,
    ) -> Result<()> {
        let resolved = xboct_log_core::resolve_task_id_any(&mut *self, key).await?;
        let project = xboct_log_core::project_of_task(&mut *self, &resolved)
            .await?
            .ok_or_else(|| AppError::not_found(format!("task {key} not found")))?;
        let access = self.access.clone();
        access.check_write(project.as_str(), || {
            AppError::not_found(format!("task {key} not found"))
        })
    }

    pub(crate) fn authorize_project_write(&self, project: &str) -> Result<()> {
        self.access.check_write(project, || {
            AppError::not_found(format!("project {project} not found"))
        })
    }

    pub(crate) async fn authorize_document_write(
        &mut self,
        id: &xboct_log_core::DocumentId,
    ) -> Result<()> {
        let project = xboct_log_core::project_of_document(&mut *self, id)
            .await?
            .ok_or_else(|| AppError::not_found(format!("document {id} not found")))?;
        let access = self.access.clone();
        access.check_write(project.as_str(), || {
            AppError::not_found(format!("document {id} not found"))
        })
    }

    pub(crate) async fn authorize_document_ref(
        &mut self,
        reference: &xboct_log_core::DocumentIdRef,
    ) -> Result<xboct_log_core::DocumentId> {
        let scope = self.read_scope();
        let id = xboct_log_core::resolve_document_id(&mut *self, &scope, reference).await?;
        self.authorize_document_write(&id).await?;
        Ok(id)
    }

    pub(crate) async fn authorize_comment_write(
        &mut self,
        id: &xboct_log_core::CommentId,
    ) -> Result<()> {
        let project = xboct_log_core::project_of_comment(&mut *self, id)
            .await?
            .ok_or_else(|| AppError::not_found(format!("comment {id} not found")))?;
        let access = self.access.clone();
        access.check_write(project.as_str(), || {
            AppError::not_found(format!("comment {id} not found"))
        })
    }

    pub(crate) async fn authorize_attachment_write(
        &mut self,
        id: &xboct_log_core::AttachmentId,
    ) -> Result<()> {
        let project = xboct_log_core::project_of_attachment(&mut *self, id)
            .await?
            .ok_or_else(|| AppError::not_found(format!("no attachment with the id {id}")))?;
        let access = self.access.clone();
        access.check_write(project.as_str(), || {
            AppError::not_found(format!("no attachment with the id {id}"))
        })
    }

    pub(crate) async fn authorize_scope_write(
        &mut self,
        id: xboct_log_core::ScopeId,
    ) -> Result<()> {
        let project = xboct_log_core::project_of_scope(&mut *self, id)
            .await?
            .ok_or_else(|| AppError::not_found(format!("scope {id} not found")))?;
        let access = self.access.clone();
        access.check_write(project.as_str(), || {
            AppError::not_found(format!("scope {id} not found"))
        })
    }

    pub fn tx(&mut self) -> Result<&mut Tx> {
        self.tx
            .as_mut()
            .ok_or_else(|| AppError::unexpected("the operation has no transaction"))
    }

    pub(crate) fn tx_and_meta(&mut self) -> Result<(&mut Tx, &RequestMeta)> {
        let tx = self
            .tx
            .as_mut()
            .ok_or_else(|| AppError::unexpected("the operation has no transaction"))?;
        Ok((tx, &self.base.meta))
    }

    pub(crate) fn stage_change(&mut self, entity: Entity, op: &'static str) {
        self.pending.push(PendingChange {
            entity,
            op,
            meta: self.base.meta.clone(),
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
    const ACCESS: OpAccess = OpAccess::Authenticated;

    type Input: DeserializeOwned + Send + JsonSchema;
    type Output: Serialize + Send + JsonSchema;

    fn authorize(
        call: &mut Call<'_>,
        input: &Self::Input,
    ) -> impl Future<Output = Result<()>> + Send {
        let _ = input;
        let result = check_access(&call.access, Self::ACCESS);
        async move { result }
    }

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
