use std::{env, path::PathBuf};

include!("../../build-support/resolve.rs");

fn main() {
    println!("cargo:rerun-if-changed=docs/rules");
    println!("cargo:rerun-if-changed=../../build-support/resolve.rs");
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let rules = load_rules(&root.join("docs/rules"));
    let rule = |id: &str| {
        rules
            .get(id)
            .unwrap_or_else(|| panic!("unknown rule {id}"))
            .clone()
    };
    let consts = [
        (
            "ASSIGNEES_CREATE_DESCRIPTION",
            format!(
                "Name of an existing assignee. {} Pass null to leave the task unassigned.",
                rule("assignees")
            ),
        ),
        (
            "ASSIGNEES_UPDATE_DESCRIPTION",
            format!(
                "Name of an existing assignee. {} Pass null to clear the assignee.",
                rule("assignees")
            ),
        ),
        ("RULE_CODE_REF", rule("code-ref")),
        ("RULE_PAGINATION", rule("pagination")),
        ("BLOCKED_REASON_DESCRIPTION", rule("blocked-reason")),
        (
            "TAGS_CREATE_DESCRIPTION",
            format!("Tags of the task, optional. {}", rule("tags")),
        ),
        (
            "TAGS_UPDATE_DESCRIPTION",
            format!(
                "Tags of the task, optional; an empty array clears them. {}",
                rule("tags")
            ),
        ),
        (
            "IDEMPOTENT_DESCRIPTION",
            format!("{} {}", rule("idempotency"), rule("idempotency-window")),
        ),
        (
            "IDEMPOTENT_TASK_DESCRIPTION",
            format!("{} {}", rule("idempotency"), rule("idempotency-window")),
        ),
        (
            "COMMENT_BODY_DESCRIPTION",
            format!(
                "Comment text as Markdown for the human reader of the task: what changed and why, in a few sentences. {}",
                rule("markdown-body")
            ),
        ),
        (
            "TASK_ID_SOURCE",
            format!("Task id of the source task in the {}", rule("task-id")),
        ),
        (
            "TASK_ID_TARGET",
            format!(
                "Full id of the other task in the relation; task_id is the first endpoint. {}",
                rule("task-id")
            ),
        ),
        (
            "TASK_ID_BLOCKED",
            format!("Task id of the blocked task in the {}", rule("task-id")),
        ),
        (
            "TASK_ID_BLOCKING",
            format!("Task id of the blocking task in the {}", rule("task-id")),
        ),
        (
            "ATTACHMENT_TASK_ID",
            format!(
                "Task id in the {}. The prefix is matched case-insensitively, so 'log-82' works too. Resolve the project prefix first and pass 'LOG-82'. When nothing matches, the error suggests close ids.",
                rule("task-id")
            ),
        ),
    ];
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("descriptions.rs");
    write_docs(&out, &[], &consts);
}
