use std::path::Path;

use serde::Serialize;

use super::*;
use crate::attachments::add_attachment_tx;
use crate::common::{NumberSequence, allocate_number_tx};
use crate::media::MediaStore;
use crate::tasks::links::{add_link_in_tx, add_link_tx, link_fields_tx};
use crate::{
    LinkType, MAX_ATTACHMENT_SIZE, Seq, Tx, WriteTarget, attachment_format, linkify_stable_refs,
};

#[derive(Debug, Clone, Serialize)]
pub struct PreparedTask {
    pub project_id: ProjectId,
    pub prefix: String,
    pub title: String,
    pub description: String,
    pub status: Status,
    pub priority: Priority,
    pub is_epic: bool,
    pub epic_id: Option<TaskKey>,
    pub scope_id: Option<i64>,
    pub code_path: Option<String>,
    pub code_symbol: Option<String>,
    pub tags: Vec<TagName>,
    pub estimate: Option<Estimate>,
    pub assignee: Option<AssigneeName>,
    pub due_at: Option<String>,
    pub blocked_reason: Option<String>,
    pub closed_at: Option<String>,
}

pub async fn prepare_task(mut sql: impl Sql, input: &NewTask) -> Result<PreparedTask> {
    let mut conn = sql.conn().await?;
    let Some(prefix) = project_prefix(&mut *conn, input.project_id.as_str()).await? else {
        return Err(AppError::missing(&input.project_id));
    };

    let status = input.status.unwrap_or(Status::Backlog);
    let priority = input.priority.unwrap_or(Priority::Medium);
    let is_epic = input.is_epic == Some(true);

    let tags = normalize_tags(input.tags.as_deref());
    let tags = crate::tags::assign_tags(&mut *conn, &tags).await?;
    let (code_path, code_symbol) = normalize_code_ref(
        input.code_path.as_ref().and_then(|value| value.as_deref()),
        input
            .code_symbol
            .as_ref()
            .and_then(|value| value.as_deref()),
    )?;
    let estimate = input.estimate.flatten();
    let assignee = match input.assignee.as_ref().and_then(Option::as_ref) {
        Some(name) => Some(crate::resolve_assignee(&mut *conn, name).await?),
        None => None,
    };
    let epic_id = input.epic_id.as_ref().and_then(|value| value.as_ref());
    let resolved_epic = match epic_id {
        Some(epic) => {
            Some(resolve_epic_id(&mut *conn, epic.as_str(), input.project_id.as_str(), None).await?)
        }
        None => None,
    };
    let fields = NormalizedTaskFields::from_values(TaskFieldValues {
        title: input.title.as_str(),
        due_at: PatchField::from_option(input.due_at.as_ref().and_then(|value| value.as_deref())),
        blocked_reason: PatchField::from_option(
            input
                .blocked_reason
                .as_ref()
                .and_then(|value| value.as_deref()),
        ),
        status,
        is_epic,
        epic_id: resolved_epic.as_ref(),
    })?;

    let scope_id = resolve_scope_ref(
        &mut *conn,
        input
            .scope_id
            .as_ref()
            .and_then(|value| value.map(ScopeId::get)),
        PatchField::from_nested(input.scope.as_ref().map(|value| value.as_deref())),
        input.project_id.as_str(),
    )
    .await?;

    let description =
        linkify_stable_refs(&mut *conn, input.description.as_deref().unwrap_or_default()).await?;

    let now = now_iso();
    Ok(PreparedTask {
        project_id: input.project_id.clone(),
        prefix,
        title: fields.title,
        description,
        status,
        priority,
        is_epic,
        epic_id: resolved_epic,
        scope_id,
        code_path,
        code_symbol,
        tags,
        estimate,
        assignee,
        due_at: fields.due_at.into_option(),
        blocked_reason: fields.blocked_reason.into_option(),
        closed_at: status.is_closed().then_some(now),
    })
}

async fn insert_prepared(
    mut sql: impl Sql,
    task: &PreparedTask,
    now: &str,
    attachments: usize,
) -> Result<Created> {
    let mut conn = sql.conn().await?;
    let number =
        allocate_number_tx(&mut *conn, NumberSequence::Task(task.project_id.as_str())).await?;
    let id = TaskUuid::generate();
    let key = format!("{}-{}", task.prefix, number);
    sqlx::query(
        "INSERT INTO tasks (id, project_id, number, title, description, status, priority, is_epic, epic_id, scope_id, code_path, code_symbol, estimate, assignee, due_at, blocked_reason, created_at, updated_at, closed_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, (SELECT task_id FROM task_keys WHERE key = ?), ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id.as_str())
    .bind(task.project_id.as_str())
    .bind(number)
    .bind(task.title.as_str())
    .bind(task.description.as_str())
    .bind(task.status.as_str())
    .bind(task.priority.as_str())
    .bind(i64::from(task.is_epic))
    .bind(task.epic_id.as_ref().map(TaskKey::as_str))
    .bind(task.scope_id)
    .bind(task.code_path.as_deref())
    .bind(task.code_symbol.as_deref())
    .bind(task.estimate.as_ref().map(|value| value.as_str()))
    .bind(task.assignee.as_ref().map(AssigneeName::as_str))
    .bind(task.due_at.as_deref())
    .bind(task.blocked_reason.as_deref())
    .bind(now)
    .bind(now)
    .bind(task.closed_at.as_deref())
    .execute(&mut *conn)
    .await?;
    for tag in &task.tags {
        sqlx::query("INSERT INTO task_tags (task_id, tag) VALUES (?, ?)")
            .bind(id.as_str())
            .bind(tag.as_str())
            .execute(&mut *conn)
            .await?;
    }

    Ok(Created {
        task: Task {
            id: TaskKey::from(key),
            project_id: task.project_id.clone(),
            number: Seq::from(number),
            title: task.title.clone(),
            description: Some(task.description.clone()),
            status: task.status,
            priority: task.priority,
            is_epic: task.is_epic,
            epic_id: task.epic_id.clone(),
            scope_id: task.scope_id.map(ScopeId::from),
            code_path: task.code_path.clone(),
            code_symbol: task.code_symbol.clone(),
            tags: task.tags.clone(),
            estimate: task.estimate,
            assignee: task.assignee.clone(),
            due_at: task.due_at.clone(),
            attachments_count: attachments as i64,
            created_at: now.to_string(),
            updated_at: now.to_string(),
            closed_at: task.closed_at.clone(),
            closed_reason: None,
            blocked_reason: task.blocked_reason.clone(),
            deleted_at: None,
            project_name: None,
            scope_name: None,
            short_description: None,
            blocked_by: Vec::new(),
            blocks: Vec::new(),
            relates_to: Vec::new(),
            duplicates: Vec::new(),
            duplicated_by: Vec::new(),
            children_counts: None,
            plan_ids: Vec::new(),
            plan_names: None,
        },
        attachments: Vec::new(),
        links: Vec::new(),
        warnings: Vec::new(),
        released: Vec::new(),
    })
}

async fn create_task_tx(tx: &mut Tx, media: &MediaStore, input: NewTask) -> Result<Created> {
    let task = prepare_task(&mut *tx, &input).await?;
    let mut files = Vec::with_capacity(input.attachments.len());
    for file in &input.attachments {
        if attachment_format(&file.filename).is_none() {
            return Err(AppError::validation(format!(
                "the file type of {} is not supported",
                file.filename
            )));
        }
        let data = file.data();
        if data.is_empty() {
            return Err(AppError::validation("the file is empty"));
        }
        if data.len() as u64 > MAX_ATTACHMENT_SIZE {
            return Err(AppError::validation(
                "the file is too large, the limit is 20 MB",
            ));
        }
        files.push((file.filename.clone(), data));
    }

    let now = now_iso();
    let mut created = insert_prepared(&mut *tx, &task, &now, files.len()).await?;
    let child_id: String = sqlx::query_scalar(
        "SELECT id FROM tasks WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(created.task.id.as_str())
    .fetch_one(&mut **tx)
    .await?;

    if let Some(epic) = task.epic_id.as_ref() {
        let row: Option<(String, String)> =
            sqlx::query_as("SELECT id, status FROM tasks WHERE id = (SELECT task_id FROM task_keys WHERE key = ?) AND deleted_at IS NULL")
                .bind(epic.as_str())
                .fetch_optional(&mut **tx)
                .await?;
        if let Some((epic_id, epic_status)) = row
            && Status::parse_db(&epic_status, "epic")? == Status::Blocked
        {
            let shifts = add_link_tx(
                tx,
                LinkType::Blocks,
                epic_id.as_str(),
                child_id.as_str(),
                &created.task.id,
            )
            .await?;
            if let Some(shift) = shifts
                .into_iter()
                .find(|shift| shift.task_id == created.task.id)
            {
                created.task.status = shift.to;
            }
        }
    }

    for link in &input.links {
        let (kind, outgoing) = link.field.kind();
        let (source, target) = if outgoing {
            (created.task.id.clone(), link.other_task_id.clone())
        } else {
            (link.other_task_id.clone(), created.task.id.clone())
        };
        let outcome = add_link_in_tx(tx, kind, &source, &target, &created.task.id).await?;
        let released = outcome
            .released
            .into_iter()
            .filter(|item| item.task_id != created.task.id)
            .collect::<Vec<_>>();
        created.released.extend(released);
        created.links.push(link.clone());
    }

    for (name, data) in files {
        let item = add_attachment_tx(tx, media, created.task.id.as_str(), &name, &data).await?;
        created.attachments.push(item);
    }

    let fields = link_fields_tx(tx, &child_id).await?;
    created.task.blocked_by = fields.blocked_by;
    created.task.blocks = fields.blocks;
    created.task.relates_to = fields.relates_to;
    created.task.duplicates = fields.duplicates;
    created.task.duplicated_by = fields.duplicated_by;
    let status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = ?")
        .bind(&child_id)
        .fetch_one(&mut **tx)
        .await?;
    created.task.status = Status::parse_db(&status, "task")?;
    created.warnings = warnings_for(&mut *tx, &created.task).await?;
    Ok(created)
}

pub async fn create_task(
    target: impl Into<WriteTarget<'_>>,
    media_dir: impl AsRef<Path>,
    input: NewTask,
) -> Result<Created> {
    let media = MediaStore::new(media_dir.as_ref());
    match target.into() {
        WriteTarget::Db(db) => {
            let mut tx = db.begin().await?;
            let value = create_task_tx(&mut tx, &media, input).await?;
            tx.commit().await?;
            Ok(value)
        }
        WriteTarget::ArcDb(db) => {
            let mut tx = db.begin().await?;
            let value = create_task_tx(&mut tx, &media, input).await?;
            tx.commit().await?;
            Ok(value)
        }
        WriteTarget::Tx(tx) => create_task_tx(tx, &media, input).await,
    }
}
