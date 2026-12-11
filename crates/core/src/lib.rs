#![deny(unsafe_code)]

pub mod activity;
pub mod attachments;
pub mod backups;
pub mod common;
pub mod db;
pub mod documents;
pub mod idempotency;
pub mod media;
mod migrations;
pub mod plans;
pub mod shape;
mod sql;
pub mod tasks;
pub mod workspace;

pub(crate) const ASSIGNEES_CREATE_DESCRIPTION: &str = concat!(
    "Name of an existing assignee. ",
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/docs/rules/assignees.md"
    )),
    " Pass null to leave the task unassigned."
);
pub(crate) const ASSIGNEES_UPDATE_DESCRIPTION: &str = concat!(
    "Name of an existing assignee. ",
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/docs/rules/assignees.md"
    )),
    " Pass null to clear the assignee."
);

pub(crate) const RULE_CODE_REF: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/rules/code-ref.md"
));

pub(crate) const RULE_PAGINATION: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/rules/pagination.md"
));

pub(crate) const BLOCKED_REASON_DESCRIPTION: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/rules/blocked-reason.md"
));

pub(crate) const TAGS_CREATE_DESCRIPTION: &str = concat!(
    "Tags of the task, optional. ",
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/rules/tags.md"))
);

pub(crate) const TAGS_UPDATE_DESCRIPTION: &str = concat!(
    "Tags of the task, optional; an empty array clears them. ",
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/rules/tags.md"))
);

pub use activity::activity_read;
pub use activity::events;
pub use activity::request_log;
pub use activity::{ActivityEntry, EntityId, prune_activity, record_activity};
pub use activity_read::{
    ActivityEntity, ActivityItem, ActivityPage, ActivitySearch, HistoryItem, HistoryPage,
    list_activity, search_activity, validate_activity_search,
};
pub use assignees::{
    AssigneeRecord, create_assignee, delete_assignee, find_assignee, list_assignees,
    rename_assignee, resolve_assignee, validate_assignee,
};
pub use attachments::{
    ATTACHMENT_PURGE_KEEP_DAYS, Attachment, AttachmentCheck, DeletedAttachment,
    MAX_ATTACHMENT_SIZE, MovedAttachment, PurgedAttachment, add_attachment,
    add_attachment_from_base64, add_attachment_from_path, attachment_by_id, attachment_uri,
    copy_attachment, delete_attachment, list_all_attachments, list_attachments,
    list_deleted_attachments, move_attachment, purge_attachment, restore_attachment,
    verify_attachments,
};
pub use auto_backup::{AutoBackup, maybe_auto_backup, newest_auto_snapshot_at};
pub use backup::{BackupFile, BackupKind, file_name as backup_file_name, list_backups, run_backup};
pub use backups::auto_backup;
pub use backups::backup;
pub use backups::restore;
pub use comments::{
    Comment, MAX_COMMENT_BODY_LENGTH, add_comment, delete_comment, edit_comment, get_comment,
    list_comments,
};
pub use common::config;
pub use common::constants::{
    APP_NAME, BLOCKED_REASON_MAX_LENGTH, CLIENT_HEADER, ContractConstants, contract_constants,
};
pub use common::error;
pub use common::fetch;
pub use common::ids;
pub use common::op_name;
pub use common::pagination;
pub use common::patch::{Overlay, PatchField};
pub use common::query;
pub use common::tool_doc::ToolDoc;
pub use config::{BackupConfig, Config, ConfigError};
pub use db::{Db, Tx};
pub use documents::{
    Document, DocumentKind, DocumentList, DocumentListEntry, DocumentPatch, DocumentQuery,
    DocumentSort, DocumentStatus, DocumentView, TextRevision, create_document, delete_document,
    documents_for_plan, get_document, get_document_by_key, link_document_to_plan,
    list_document_revisions, list_documents, query_documents, require_document,
    resolve_document_id, restore_document, unlink_document_from_plan, update_document,
};
pub use error::{AppError, AppErrorKind, ConflictReason, ErrorStatus, Result, require_version};
pub use events::{ActivitySource, ChangeEvent, Entity, Events, entity_of};
pub use idempotency::{IdempotencyKey, find_fresh, fingerprint, store};
pub use ids::{
    AssigneeName, AttachmentId, CommentId, DocumentId, DocumentIdRef, DocumentKey, PlanId,
    PlanIdRef, PlanKey, PlanNoteId, Prefix, ProjectId, ScopeId, Seq, TagName, TaskKey, TaskOrd,
    TaskUuid,
};
pub use media::{
    AttachmentContents, AttachmentFormat, AttachmentKind, attachment_format, read_attachment_file,
    read_deleted_attachment_file,
};
pub use op_name::OpName;
pub use pagination::{DEFAULT_LIMIT, Limit, MAX_LIMIT, Offset, validate_limit, validate_offset};
pub use plans::items::{
    PlanItem, PlanNote, add_plan_items, add_plan_note, delete_plan_note, edit_plan_note,
    list_deleted_plan_notes, list_plan_items, list_plan_note_revisions, list_plan_notes,
    list_plan_roots, remove_plan_item, reorder_plan_items, restore_plan_note,
};
pub use plans::{
    Plan, PlanCounts, PlanOrder, PlanPatch, PlanRef, PlanStatus, PlanWithCounts, count_plan_items,
    create_plan, delete_plan, get_plan, get_plan_by_key, list_deleted_plans, list_plans,
    plan_counts, require_plan, resolve_plan_id, restore_plan, update_plan,
};
pub use projects::{
    INBOX_PROJECT_ID, INBOX_PROJECT_PREFIX, NewProject, Project, ProjectDetails, ProjectPatch,
    ProjectWithCounts, RESERVED_PROJECT_PREFIXES, ScopeCount, create_project, ensure_inbox,
    get_project, list_projects, normalize_prefix, normalize_repo, optional_repo, project_by_repo,
    project_details, project_prefix_error, project_with_counts, repo_error, require_repo,
    resolve_project_ref, update_project,
};
pub use request_log::{
    RequestLogEntry, RequestLogExport, RequestLogFilter, RequestLogItem, RequestLogPage,
    RequestStatus, export_request_log, params_hash, prune_request_log, record_request,
    redact_params, search_request_log,
};
pub use restore::{
    RestoreOutcome, SnapshotInfo, inspect_snapshot, resolve_backup, restore_backup,
    restore_snapshot_offline,
};
pub use scheduler::{
    catch_up, ms_until_next, run_scheduled, scheduled_for, start as start_scheduler,
};
pub use scopes::{
    Scope, ScopeCounts, ScopeDeleteReport, ScopeWithCounts, count_tasks_by_scope, create_scope,
    delete_scope_detailed, find_scope_by_name, get_scope, list_scopes, preview_scope_delete,
    scoped_project_ids, update_scope,
};
pub use shape::{DataShape, MIN_GROUP, ShapeFact, data_shape};
pub use tags::{
    TAG_NAME_MAX_LENGTH, TagCount, TagInventoryEntry, TagQuery, TagRecord, ensure_tag, get_tag,
    list_dictionary, list_tag_inventory, list_tags, normalize_tag_name, rename_tag,
    set_tag_archived, tag_name_error, validate_tags,
};
pub use tasks::{
    BlockingInfo, Change, Closed, ClosedReason, Created, Deleted, EpicSummary, Estimate,
    FieldSelection, LinkFilter, LinkType, Linked, NewTask, OneOrList, Order, Priority,
    ReleasedLink, Revision, RevisionsPage, SearchQuery, SearchTerm, Sort, Status, Task, TaskField,
    TaskFilters, TaskList, TaskListEntry, TaskMany, TaskPatch, TaskStats, TaskView, UpdateOutcome,
    Updated, add_blocker, add_link, close_task, close_task_detailed, count_by_status,
    count_epic_children_by_status, create_task, delete_task, get_task, get_tasks_by_ids,
    link_changes, list_revisions, list_tasks, move_task, now_iso, parse_search_query, prepare_task,
    remove_blocker, remove_link, resolve_task_id, resolve_task_id_any, restore_task, task_options,
    task_stats, update_task, update_task_detailed, warnings_for,
};
pub use workspace::assignees;
pub use workspace::comments;
pub use workspace::projects;
pub use workspace::scheduler;
pub use workspace::scopes;
pub use workspace::tags;
