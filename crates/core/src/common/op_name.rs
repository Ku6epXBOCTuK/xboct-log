use super::tool_doc::ToolDoc;

mod generated_docs {
    include!(concat!(env!("OUT_DIR"), "/tool_docs.rs"));
}

macro_rules! op_names {
    ($($variant:ident => $name:literal, $summary:literal),+ $(,)?) => {
        #[derive(
            Debug,
            Clone,
            Copy,
            PartialEq,
            Eq,
            Hash,
            serde::Serialize,
            serde::Deserialize,
            schemars::JsonSchema,
        )]
        #[serde(rename_all = "snake_case")]
        pub enum OpName {
            $($variant),+
        }

        impl OpName {
            pub const ALL: &'static [OpName] = &[$(OpName::$variant),+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(OpName::$variant => $name),+
                }
            }

            pub fn doc(self) -> ToolDoc {
                match self {
                    $(
                        OpName::$variant => ToolDoc {
                            summary: $summary,
                            body: generated_docs::body($name),
                        },
                    )+
                }
            }
        }

        impl std::fmt::Display for OpName {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(self.as_str())
            }
        }
    };
}

op_names![
    TasksHistory => "tasks_history", "Show the change log of one task: time, source, client and touched fields.",
    ActivityList => "activity_list", "Read the interaction log of the whole backlog with filters and pagination.",
    RequestLogList => "request_log_list", "Read the log of MCP tool calls, kept for analysing how agents use the tracker.",
    RequestLogExport => "request_log_export", "Export the MCP tool-call log as newline-delimited JSON, one call per line, oldest first.",
    AttachmentsList => "attachments_list", "List the files attached to one task, without the ones deleted.",
    AttachmentsDeletedList => "attachments_deleted_list", "List the soft-deleted attachments, newest deletion first.",
    AttachmentsAdd => "attachments_add", "Attach a file to a task.",
    AttachmentsDelete => "attachments_delete", "Soft-delete one attachment of a task; it can be restored for 30 days.",
    AttachmentsRestore => "attachments_restore", "Restore a soft-deleted attachment: it goes back to the task it was attached to, nothing is copied or moved.",
    AttachmentsMove => "attachments_move", "Move an attachment to another task.",
    AttachmentsCopy => "attachments_copy", "Copy an attachment to another task.",
    AttachmentsPurge => "attachments_purge", "Remove a soft-deleted attachment for good.",
    AttachmentsVerify => "attachments_verify", "Check the files of the attachments: which ones are still in the media folder and which ones are gone.",
    BackupCreate => "backup_create", "Create a manual backup of the database.",
    BackupList => "backup_list", "List the existing database backups: the auto snapshots taken before MCP writes, the daily and weekly copies and the manual ones.",
    BackupsInspect => "backups_inspect", "Check a backup before restoring it: header, integrity and contents.",
    BackupsRestore => "backups_restore", "Replace the whole database with the chosen backup.",
    TasksAddBlocker => "tasks_add_blocker", "Link two tasks: the task `task_id` becomes blocked by the task `blocked_by` (that is the blocker).",
    TasksRemoveBlocker => "tasks_remove_blocker", "Remove a blocking link that was recorded by mistake: the task `task_id` is no longer blocked by the task `blocked_by`.",
    TasksAddLink => "tasks_add_link", "Add a typed link between two tasks.",
    TasksRemoveLink => "tasks_remove_link", "Remove a relates_to or duplicates link between two tasks.",
    TasksCommentsList => "tasks_comments_list", "List the comments of a task, oldest first.",
    TasksCommentsAdd => "tasks_comments_add", "Add a comment to a task.",
    TasksCommentsEdit => "tasks_comments_edit", "Edit the text of a comment by comment_id, the `id` field of an item from tasks_comments_list.",
    TasksCommentsDelete => "tasks_comments_delete", "Soft-delete a comment by comment_id, the `id` field of an item from tasks_comments_list.",
    TasksOptions => "tasks_options", "List tasks as a compact picker source: used to fill the epic, blocker and related-task lists of the forms.",
    ProjectsList => "projects_list", "List projects; set includeArchived to also return archived ones.",
    ProjectsGet => "projects_get", "Get a project by id with task and epic counts.",
    ProjectsCreate => "projects_create", "Create a project.",
    ProjectsUpdate => "projects_update", "Rename a project, change its archived flag or set its repository.",
    TasksRevisionsList => "tasks_revisions_list", "Read the previous texts of one task: the description and the comment bodies that were replaced by an edit.",
    ScopesList => "scopes_list", "List scopes with their task and epic counts.",
    ScopesGet => "scopes_get", "Get a scope by id with its task and epic counts.",
    ScopesProjectIds => "scopes_project_ids", "List ids of all projects that have at least one scope.",
    ScopesCreate => "scopes_create", "Create a scope in a project.",
    ScopesUpdate => "scopes_update", "Rename a scope by scope_id: pass the new name in patch next to scope_id (e.g. {scope_id: 3, patch: {name: 'Design'}}).",
    ScopesDelete => "scopes_delete", "Delete a scope by scope_id; its tasks lose the scope assignment.",
    TasksStats => "tasks_stats", "Read aggregate task counts per status and per epic.",
    TasksList => "tasks_list", "List tasks with filters, sorting and pagination.",
    TasksDeletedList => "tasks_deleted_list", "List the soft-deleted tasks of the backlog: the ones that were deleted and are still recoverable.",
    TasksGetMany => "tasks_get_many", "Get multiple tasks by their IDs in a single call.",
    TasksGet => "tasks_get", "Get a single task by task_id.",
    TasksCreate => "tasks_create", "Create a task.",
    TasksCreateMany => "tasks_create_many", "Create several tasks in one call.",
    TasksUpdate => "tasks_update", "Update fields of an existing task by task_id.",
    TasksUpdateMany => "tasks_update_many", "Update several tasks in one call.",
    TasksClose => "tasks_close", "Close a task by task_id with a reason: 'fixed' -> done, 'wontfix' | 'obsolete' | 'duplicate' | 'not-reproduced' -> cancelled.",
    TasksCloseMany => "tasks_close_many", "Close several tasks in one call.",
    TasksDelete => "tasks_delete", "Soft-delete a task by task_id.",
    TasksRestore => "tasks_restore", "Restore a soft-deleted task by task_id: clears deleted_at and the task is back on the board.",
    TasksMove => "tasks_move", "Move a task to another project: project_id is the destination project.",
    TagsList => "tags_list", "Read the tags in use: every tag with the number of tasks that carry it and the number of open ones.",
    TagsDictionary => "tags_dictionary", "List every tag name in the dictionary, including the tags that no task carries yet.",
    TagsInventory => "tags_inventory", "The whole tag dictionary including the archived tags and the tags no task carries, with usage counts.",
    TagsCreate => "tags_create", "Add a tag to the dictionary.",
    TagsUpdate => "tags_update", "Archive or restore a tag by name: pass archived in patch next to name (e.g. {name: 'design', patch: {archived: true}}).",
    TagsRename => "tags_rename", "Rename a tag everywhere: the dictionary entry and every task that carries it.",
    AssigneesList => "assignees_list", "List every assignee in the dictionary with the number of tasks assigned to each.",
    AssigneesCreate => "assignees_create", "Add a person to the assignees dictionary. Name matching is case-insensitive; the original case is kept.",
    AssigneesRename => "assignees_rename", "Rename an assignee everywhere: assigned tasks follow the new name.",
    AssigneesDelete => "assignees_delete", "Delete an assignee from the dictionary; tasks that carry it become unassigned.",
    PlansList => "plans_list", "List all plans across every project: a plan has no project_id and its items may come from any project.",
    PlansGet => "plans_get", "Get one plan by plan_id (short key 'PL-1' or UUID) with tasks_count and closed_tasks_count.",
    PlansCreate => "plans_create", "Create a global plan.",
    PlansUpdate => "plans_update", "Patch a plan's key, name, description or status.",
    PlansDelete => "plans_delete", "Soft-delete a plan by plan_id (short key 'PL-1' or UUID).",
    PlansRestore => "plans_restore", "Restore a soft-deleted plan by plan_id (short key 'PL-1' or UUID) with all its items, positions, notes and document links.",
    PlansItemsAdd => "plans_items_add", "Add several tasks or epics to a plan in one call; existing roots are kept.",
    PlansItemsList => "plans_items_list", "List the tasks of one plan in execution order: children of epics and blockers are included, epics are hidden unless include_epics is true, unfinished first by default.",
    PlansItemsRemove => "plans_items_remove", "Remove one root task or epic from a plan by plan_id (short key 'PL-1' or UUID) and task_id.",
    PlansReorder => "plans_reorder", "Set the order of all plan members: task_ids lists every member once, epics after their children, blockers before blocked tasks.",
    PlansNotesList => "plans_notes_list", "List the notes of one plan, oldest first; deleted notes are hidden.",
    PlansNotesAdd => "plans_notes_add", "Add a Markdown note to an item of a plan.",
    PlansNotesEdit => "plans_notes_edit", "Replace the body of a plan note by note_id.",
    PlansNotesDelete => "plans_notes_delete", "Soft-delete a plan note by id.",
    PlansNotesRestore => "plans_notes_restore", "Restore a soft-deleted plan note by note_id with its body and revisions.",
    PlansNotesDeletedList => "plans_notes_deleted_list", "List the soft-deleted notes of one plan, newest first.",
    PlansNotesRevisionsList => "plans_notes_revisions_list", "List the earlier bodies of a plan note, newest first.",
    DocumentsList => "documents_list", "List working documents (ADRs, PRDs, architecture, research, workflow notes, guides, specs) across every project.",
    DocumentsGet => "documents_get", "Get one document by document_id: either the internal id or its project key 'PREFIX-DOC-NNN' (e.g. 'BRUL-DOC-1').",
    DocumentsCreate => "documents_create", "Create a document in a project with a kind and a Markdown body.",
    DocumentsUpdate => "documents_update", "Patch a document's kind, title, body, status or source_file.",
    DocumentsDelete => "documents_delete", "Soft-delete a document by document_id (internal id or 'PREFIX-DOC-NNN' key).",
    DocumentsRestore => "documents_restore", "Restore a soft-deleted document by document_id (internal id or 'PREFIX-DOC-NNN' key) with its links and revisions.",
    DocumentsRevisionsList => "documents_revisions_list", "List the earlier body texts of a document, newest first.",
    PlansDocumentsList => "plans_documents_list", "List the documents linked to a plan.",
    PlansDocumentsLink => "plans_documents_link", "Link a document to a plan.",
    PlansDocumentsUnlink => "plans_documents_unlink", "Remove a document link from a plan; the document stays.",
    Hook => "hook", "Close tasks found by repository from a hook payload.",
    Health => "health", "Report the app name, version and instance id.",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_through_serde() {
        for name in OpName::ALL {
            let text = serde_json::to_value(name).unwrap();
            assert_eq!(text.as_str(), Some(name.as_str()));
            let parsed: OpName = serde_json::from_value(text).unwrap();
            assert_eq!(parsed, *name);
            assert_eq!(name.to_string(), name.as_str());
        }
    }

    #[test]
    fn rejects_a_name_that_is_not_an_operation() {
        let error = serde_json::from_value::<OpName>(serde_json::json!("tasks_missing"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("unknown variant"), "{error}");
        assert!(serde_json::from_value::<OpName>(serde_json::json!("")).is_err());
    }
}
