#![forbid(unsafe_code)]

use std::{future::Future, sync::Arc};

use chrono::Local;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use xboct_log_core::{
    ActivityEntry, ActivitySource, AppError, AutoBackup, Config, Db, Entity, Events,
    IdempotencyKey, NewTask, OpName, Overlay, Result, ToolDoc, find_fresh, fingerprint,
    maybe_auto_backup, prepare_task, record_activity, store,
};

mod effects;
pub mod entities;
mod middleware;
pub mod records;
pub mod schema;
pub mod system;
pub mod validation;
pub use entities::assignees;
pub use entities::backups;
pub use entities::plans;
pub use entities::projects;
pub use entities::scopes;
pub use entities::tasks;
pub use records::activity;
pub use records::attachments;
pub use records::comments;
pub use records::documents;
pub use records::request_log;
pub use records::tags;

pub(crate) const IDEMPOTENT_DESCRIPTION: &str = concat!(
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../core/docs/rules/idempotency.md"
    )),
    " ",
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../core/docs/rules/idempotency-window.md"
    ))
);

pub(crate) const IDEMPOTENT_TASK_DESCRIPTION: &str = concat!(
    "Create a new task even when the same task was created recently. ",
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../core/docs/rules/idempotency-window.md"
    ))
);

pub(crate) const COMMENT_BODY_DESCRIPTION: &str = concat!(
    "Comment text as Markdown for the human reader of the task: what changed and why, in a few sentences. ",
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../core/docs/rules/markdown-body.md"
    ))
);

pub(crate) const TASK_ID_SOURCE: &str = concat!(
    "Task id of the source task in the ",
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../core/docs/rules/task-id.md"
    ))
);

pub(crate) const TASK_ID_TARGET: &str = concat!(
    "Task id of the target task in the ",
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../core/docs/rules/task-id.md"
    ))
);

pub(crate) const TASK_ID_BLOCKED: &str = concat!(
    "Task id of the blocked task in the ",
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../core/docs/rules/task-id.md"
    ))
);

pub(crate) const TASK_ID_BLOCKING: &str = concat!(
    "Task id of the blocking task in the ",
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../core/docs/rules/task-id.md"
    ))
);

pub(crate) const ATTACHMENT_TASK_ID: &str = concat!(
    "Task id in the ",
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../core/docs/rules/task-id.md"
    )),
    " The prefix is matched case-insensitively, so 'log-82' works too. Resolve the project",
    " prefix first and pass 'LOG-82'. When nothing matches, the error suggests close ids."
);

pub fn schema_of<T: JsonSchema>() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap_or(serde_json::Value::Null)
}

pub async fn key_for<O: Op + ?Sized>(
    canonical: Value,
    force: bool,
) -> Result<Option<IdempotencyKey>> {
    Ok(Some(IdempotencyKey {
        fingerprint: fingerprint(O::NAME.as_str(), &canonical),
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
    const NAME: OpName;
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

async fn execute<O: Op>(ctx: &Ctx, input: O::Input) -> Result<serde_json::Value> {
    let idempotency = O::idempotency(ctx, &input).await?;
    if O::KIND == Kind::Command
        && let Some(key) = &idempotency
        && let Some(response) = find_fresh(
            &ctx.db,
            O::NAME.as_str(),
            key,
            ctx.config.idempotency_window_secs,
            Local::now(),
        )
        .await?
    {
        return Ok(response);
    }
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

    let change = O::run(ctx, input).await?;
    let value = serde_json::to_value(&change.value)
        .map_err(|error| xboct_log_core::AppError::unexpected(error.to_string()))?;

    if O::KIND == Kind::Command {
        for entity in change.entities {
            ctx.events
                .publish_change(entity, O::NAME.as_str(), ctx.source, ctx.client.clone());
        }
        if !change.activity.is_empty() {
            record_activity(
                &ctx.db,
                ctx.source,
                O::NAME.as_str(),
                &change.activity,
                ctx.client.as_deref(),
                Local::now(),
            )
            .await?;
        }
    }
    if O::KIND == Kind::Command
        && let Some(key) = &idempotency
    {
        store(&ctx.db, O::NAME.as_str(), key, Local::now(), &value).await?;
    }
    Ok(value)
}

#[macro_export]
macro_rules! ops {
	($($op:ty),+ $(,)?) => {
		pub fn metadata() -> ::std::vec::Vec<$crate::OpInfo> {
			::std::vec![
				$($crate::OpInfo {
					name: <$op as $crate::Op>::NAME.as_str(),
					kind: <$op as $crate::Op>::KIND,
					mcp: <$op as $crate::Op>::MCP,
					webhook: <$op as $crate::Op>::WEBHOOK,
					lazy: <$op as $crate::Op>::LAZY,
					doc: <$op as $crate::Op>::NAME.doc(),
				}),+
			]
		}

		pub fn operation_schema(
			name: &str,
		) -> ::std::option::Option<(
			&'static str,
			::serde_json::Value,
			::serde_json::Value,
		)> {
			$(
				if name == <$op as $crate::Op>::NAME.as_str() {
					return ::std::option::Option::Some((
						<$op as $crate::Op>::NAME.as_str(),
						$crate::schema_of::<<$op as $crate::Op>::Input>(),
						$crate::schema_of::<<$op as $crate::Op>::Output>(),
					));
				}
			)+
			::std::option::Option::None
		}

		pub fn tool_schema(
			name: &str,
		) -> ::std::option::Option<(::serde_json::Value, ::serde_json::Value)> {
			$(
				if <$op as $crate::Op>::MCP && name == <$op as $crate::Op>::NAME.as_str() {
					return ::std::option::Option::Some((
						$crate::schema_of::<<$op as $crate::Op>::Input>(),
						$crate::schema_of::<<$op as $crate::Op>::Output>(),
					));
				}
			)+
			::std::option::Option::None
		}

		pub async fn dispatch(
			ctx: &$crate::Ctx,
			name: &str,
			input: ::serde_json::Value,
		) -> ::xboct_log_core::Result<::serde_json::Value> {
			$(
				if name == <$op as $crate::Op>::NAME.as_str() {
					let parsed = $crate::validation::parse_input::<$op>(name, input.clone())?;
					let mut value = $crate::execute::<$op>(ctx, parsed).await?;
					if ctx.source == ::xboct_log_core::ActivitySource::Mcp {
						$crate::middleware::mcp_response(&mut value);
					}
					return ::std::result::Result::Ok(value);
				}
			)+
			::std::result::Result::Err(
				::xboct_log_core::AppError::not_found(format!("no operation named {name}")),
			)
		}
	};
}

pub use entities::assignees::{
    AssigneesCreate, AssigneesDelete, AssigneesList, AssigneesRename, DeleteInput, DeleteOutput,
};
pub use entities::backups::{BackupCreate, BackupListOp, BackupsInspect, BackupsRestore};
pub use entities::hooks::{HookClose, HookCloseInput, TaskRef};
pub use entities::plans::{
    PlansCreate, PlansDelete, PlansGet, PlansItemsAdd, PlansItemsList, PlansItemsRemove, PlansList,
    PlansListInput, PlansNotesAdd, PlansNotesDelete, PlansNotesDeletedList, PlansNotesEdit,
    PlansNotesList, PlansNotesRestore, PlansNotesRevisionsList, PlansReorder, PlansRestore,
    PlansUpdate,
};
pub use entities::projects::{ProjectsCreate, ProjectsGet, ProjectsList, ProjectsUpdate};
pub use entities::scopes::{
    ScopesCreate, ScopesDelete, ScopesGet, ScopesList, ScopesProjectIds, ScopesUpdate,
};
pub use entities::tasks::{
    TasksAddBlocker, TasksAddLink, TasksClose, TasksCloseMany, TasksCreate, TasksCreateMany,
    TasksDelete, TasksDeletedList, TasksGet, TasksGetMany, TasksList, TasksMove, TasksOptions,
    TasksRemoveBlocker, TasksRemoveLink, TasksRestore, TasksRevisionsList, TasksStats, TasksUpdate,
    TasksUpdateMany,
};
pub use records::activity::{ActivitiesList, TasksHistory};
pub use records::attachments::{
    AttachmentsAdd, AttachmentsCopy, AttachmentsDelete, AttachmentsDeletedList, AttachmentsList,
    AttachmentsMove, AttachmentsPurge, AttachmentsRestore, AttachmentsVerify,
};
pub use records::comments::{CommentsAdd, CommentsDelete, CommentsEdit, CommentsList};
pub use records::documents::{
    DocumentsCreate, DocumentsDelete, DocumentsGet, DocumentsList, DocumentsRestore,
    DocumentsRevisionsList, DocumentsUpdate, PlansDocumentsLink, PlansDocumentsList,
    PlansDocumentsUnlink,
};
pub use records::request_log::{RequestLogExport, RequestLogList};
pub use records::tags::{
    TagsCreate, TagsDictionary, TagsInventory, TagsList, TagsRename, TagsUpdate,
};
pub use system::HealthOp;

crate::ops![
    TasksHistory,
    ActivitiesList,
    RequestLogList,
    RequestLogExport,
    AttachmentsList,
    AttachmentsDeletedList,
    AttachmentsAdd,
    AttachmentsDelete,
    AttachmentsRestore,
    AttachmentsMove,
    AttachmentsCopy,
    AttachmentsPurge,
    AttachmentsVerify,
    BackupCreate,
    BackupListOp,
    BackupsInspect,
    BackupsRestore,
    TasksAddBlocker,
    TasksRemoveBlocker,
    TasksAddLink,
    TasksRemoveLink,
    CommentsList,
    CommentsAdd,
    CommentsEdit,
    CommentsDelete,
    TasksOptions,
    ProjectsList,
    ProjectsGet,
    ProjectsCreate,
    ProjectsUpdate,
    TasksRevisionsList,
    ScopesList,
    ScopesGet,
    ScopesProjectIds,
    ScopesCreate,
    ScopesUpdate,
    ScopesDelete,
    TasksStats,
    TasksList,
    TasksDeletedList,
    TasksGetMany,
    TasksGet,
    TasksCreate,
    TasksCreateMany,
    TasksUpdate,
    TasksUpdateMany,
    TasksClose,
    TasksCloseMany,
    TasksDelete,
    TasksRestore,
    TasksMove,
    TagsList,
    TagsDictionary,
    TagsInventory,
    TagsCreate,
    TagsUpdate,
    TagsRename,
    AssigneesList,
    AssigneesCreate,
    AssigneesRename,
    AssigneesDelete,
    PlansList,
    PlansGet,
    PlansCreate,
    PlansUpdate,
    PlansDelete,
    PlansRestore,
    PlansItemsAdd,
    PlansItemsList,
    PlansItemsRemove,
    PlansReorder,
    PlansNotesList,
    PlansNotesAdd,
    PlansNotesEdit,
    PlansNotesDelete,
    PlansNotesRestore,
    PlansNotesDeletedList,
    PlansNotesRevisionsList,
    DocumentsList,
    DocumentsGet,
    DocumentsCreate,
    DocumentsUpdate,
    DocumentsDelete,
    DocumentsRestore,
    DocumentsRevisionsList,
    PlansDocumentsList,
    PlansDocumentsLink,
    PlansDocumentsUnlink,
    HookClose,
    HealthOp,
];

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;
    use xboct_log_core::{Config, ProjectId, list_activity};

    use super::*;

    struct PlainCommand;
    struct ChangedCommand;

    impl Op for PlainCommand {
        const NAME: OpName = OpName::TagsCreate;
        const KIND: Kind = Kind::Command;
        const MCP: bool = false;

        type Input = EmptyInput;
        type Output = EmptyInput;

        async fn run(_ctx: &Ctx, _input: Self::Input) -> Result<Change<Self::Output>> {
            Ok(Change::plain(EmptyInput {}))
        }
    }

    impl Op for ChangedCommand {
        const NAME: OpName = OpName::TagsCreate;
        const KIND: Kind = Kind::Command;
        const MCP: bool = false;

        type Input = EmptyInput;
        type Output = EmptyInput;

        async fn run(_ctx: &Ctx, _input: Self::Input) -> Result<Change<Self::Output>> {
            Ok(Change::changed(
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
