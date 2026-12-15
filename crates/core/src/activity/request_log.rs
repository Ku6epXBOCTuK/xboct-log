use chrono::{DateTime, Local};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, QueryBuilder, Sqlite};

use crate::{ActivitySource, AppError, Db, Limit, LoggedContext, Offset, RequestMeta, Result, Sql};

const OMITTED_VALUE: &str = "<omitted>";
const OMITTED_FIELDS: [&str; 1] = ["content_base64"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RequestStatus {
    Ok,
    Error,
}

impl RequestStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            RequestStatus::Ok => "ok",
            RequestStatus::Error => "error",
        }
    }
}

impl TryFrom<String> for RequestStatus {
    type Error = AppError;

    fn try_from(raw: String) -> Result<Self> {
        match raw.as_str() {
            "ok" => Ok(RequestStatus::Ok),
            "error" => Ok(RequestStatus::Error),
            _ => Err(AppError::unexpected(format!(
                "unknown request status: {raw}"
            ))),
        }
    }
}

#[derive(Debug, Clone)]
pub enum RequestOutcome {
    Ok,
    Error { kind: String, message: String },
}

impl RequestOutcome {
    fn status(&self) -> RequestStatus {
        match self {
            RequestOutcome::Ok => RequestStatus::Ok,
            RequestOutcome::Error { .. } => RequestStatus::Error,
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema, FromRow)]
pub struct RequestLogRecord {
    #[sqlx(rename = "created_at")]
    pub ts: String,
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub context: LoggedContext,
    pub op: String,
    pub params_hash: String,
    #[sqlx(json)]
    pub params: Value,
    #[sqlx(try_from = "String")]
    pub status: RequestStatus,
    pub error_kind: Option<String>,
    pub error_message: Option<String>,
    pub duration_ms: i64,
}

impl RequestLogRecord {
    pub fn new(
        meta: &RequestMeta,
        op: impl Into<String>,
        params: Value,
        outcome: RequestOutcome,
        duration_ms: i64,
        now: DateTime<Local>,
    ) -> Self {
        let op = op.into();
        let status = outcome.status();
        let (error_kind, error_message) = match outcome {
            RequestOutcome::Ok => (None, None),
            RequestOutcome::Error { kind, message } => (Some(kind), Some(message)),
        };
        Self {
            ts: now
                .with_timezone(&chrono::Utc)
                .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            context: LoggedContext::from(meta),
            params_hash: params_hash(&op, &params),
            params: omit_payloads(&params),
            op,
            status,
            error_kind,
            error_message,
            duration_ms,
        }
    }
}

#[derive(Debug, Default)]
pub struct RequestLogFilter {
    pub op: Option<String>,
    pub status: Option<RequestStatus>,
    pub source: Option<ActivitySource>,
    pub client: Option<String>,
    pub actor: Option<String>,
    pub instance_id: Option<String>,
    pub params_hash: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RequestLogPage {
    pub items: Vec<RequestLogRecord>,
    pub total: i64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RequestLogExport {
    pub content: String,
    pub count: i64,
}

pub fn omit_payloads(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut prepared = Map::new();
            for (key, child) in map {
                if OMITTED_FIELDS.contains(&key.as_str()) {
                    prepared.insert(key.clone(), Value::String(OMITTED_VALUE.to_string()));
                } else {
                    prepared.insert(key.clone(), omit_payloads(child));
                }
            }
            Value::Object(prepared)
        }
        Value::Array(items) => Value::Array(items.iter().map(omit_payloads).collect()),
        other => other.clone(),
    }
}

fn sorted_params(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<_> = map.iter().collect();
            entries.sort_by(|left, right| left.0.cmp(right.0));
            let mut sorted = Map::new();
            for (key, child) in entries {
                sorted.insert(key.clone(), sorted_params(child));
            }
            Value::Object(sorted)
        }
        Value::Array(items) => Value::Array(items.iter().map(sorted_params).collect()),
        other => other.clone(),
    }
}

pub fn params_hash(op: &str, params: &Value) -> String {
    let params = omit_payloads(params);
    let canonical = serde_json::to_string(&sorted_params(&params)).unwrap_or_default();
    let digest = Sha256::digest(format!("{op}\n{canonical}").as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub async fn record_request(db: &Db, record: &RequestLogRecord) -> Result<u64> {
    if !db.table_exists("request_log").await? {
        return Ok(0);
    }
    let RequestLogRecord {
        ts,
        context:
            LoggedContext {
                source,
                client,
                actor,
                instance_id,
            },
        op,
        params_hash,
        params,
        status,
        error_kind,
        error_message,
        duration_ms,
    } = record;
    let raw =
        serde_json::to_string(params).map_err(|error| AppError::unexpected(error.to_string()))?;
    let result = sqlx::query(
        "INSERT INTO request_log (created_at, source, client, actor, instance_id, op, params_hash, params, status, error_kind, error_message, duration_ms)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(ts)
    .bind(source.as_str())
    .bind(client.as_deref())
    .bind(actor.as_deref())
    .bind(instance_id.as_deref())
    .bind(op)
    .bind(params_hash)
    .bind(raw)
    .bind(status.as_str())
    .bind(error_kind)
    .bind(error_message)
    .bind(duration_ms)
    .execute(db.pool())
    .await?;
    Ok(result.rows_affected())
}

fn request_log_columns() -> String {
    format!(
        "SELECT created_at, {}, op, params_hash, params, status, error_kind, error_message, duration_ms FROM request_log WHERE 1 = 1",
        LoggedContext::select_columns()
    )
}

fn push_filters(query: &mut QueryBuilder<Sqlite>, filter: &RequestLogFilter) {
    if let Some(op) = &filter.op {
        query.push(" AND op = ").push_bind(op.as_str());
    }
    if let Some(status) = &filter.status {
        query.push(" AND status = ").push_bind(status.as_str());
    }
    if let Some(source) = &filter.source {
        query.push(" AND source = ").push_bind(source.as_str());
    }
    if let Some(client) = &filter.client {
        query.push(" AND client = ").push_bind(client.as_str());
    }
    if let Some(actor) = &filter.actor {
        query.push(" AND actor = ").push_bind(actor.as_str());
    }
    if let Some(instance_id) = &filter.instance_id {
        query
            .push(" AND instance_id = ")
            .push_bind(instance_id.as_str());
    }
    if let Some(hash) = &filter.params_hash {
        query.push(" AND params_hash = ").push_bind(hash.as_str());
    }
    if let Some(from) = &filter.from {
        query.push(" AND created_at >= ").push_bind(from.as_str());
    }
    if let Some(to) = &filter.to {
        query.push(" AND created_at <= ").push_bind(to.as_str());
    }
}

pub async fn search_request_log(
    mut sql: impl Sql,
    filter: &RequestLogFilter,
    limit: Limit,
    offset: Offset,
) -> Result<RequestLogPage> {
    let mut conn = sql.conn().await?;
    if !crate::sql::table_exists(&mut *conn, "request_log").await? {
        return Ok(RequestLogPage {
            items: Vec::new(),
            total: 0,
        });
    }

    let mut count = QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM request_log WHERE 1 = 1");
    push_filters(&mut count, filter);
    let total: i64 = count.build_query_scalar().fetch_one(&mut *conn).await?;

    let mut query = QueryBuilder::<Sqlite>::new(request_log_columns());
    push_filters(&mut query, filter);
    query
        .push(" ORDER BY id DESC LIMIT ")
        .push_bind(limit.get())
        .push(" OFFSET ")
        .push_bind(offset.get());
    let items = query.build_query_as().fetch_all(&mut *conn).await?;
    Ok(RequestLogPage { items, total })
}

pub async fn export_request_log(
    mut sql: impl Sql,
    filter: &RequestLogFilter,
    limit: Limit,
    offset: Offset,
) -> Result<RequestLogExport> {
    let mut conn = sql.conn().await?;
    if !crate::sql::table_exists(&mut *conn, "request_log").await? {
        return Ok(RequestLogExport {
            content: String::new(),
            count: 0,
        });
    }
    let mut query = QueryBuilder::<Sqlite>::new(request_log_columns());
    push_filters(&mut query, filter);
    query
        .push(" ORDER BY id ASC LIMIT ")
        .push_bind(limit.get())
        .push(" OFFSET ")
        .push_bind(offset.get());
    let items: Vec<RequestLogRecord> = query.build_query_as().fetch_all(&mut *conn).await?;
    let mut content = String::new();
    for item in items {
        let line = serde_json::to_string(&item)
            .map_err(|error| AppError::unexpected(error.to_string()))?;
        content.push_str(&line);
        content.push('\n');
    }
    Ok(RequestLogExport {
        count: content.lines().count() as i64,
        content,
    })
}

pub async fn prune_request_log(db: &Db, keep_days: i64, now: DateTime<Local>) -> Result<u64> {
    if !db.table_exists("request_log").await? {
        return Ok(0);
    }
    let cutoff = (now - chrono::Duration::days(keep_days))
        .with_timezone(&chrono::Utc)
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let result = sqlx::query("DELETE FROM request_log WHERE created_at < ?")
        .bind(cutoff)
        .execute(db.pool())
        .await?;
    Ok(result.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DEFAULT_LIMIT, MAX_LIMIT, validate_limit, validate_offset};
    use chrono::TimeZone;
    use serde_json::json;
    use xboct_log_test_support::scratch_dir;

    fn parts(default: i64, max: i64) -> (Limit, Offset) {
        (
            validate_limit(None, default, max).unwrap(),
            validate_offset(None).unwrap(),
        )
    }

    fn at(day: u32, hour: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 1, day, hour, 0, 0)
            .single()
            .unwrap()
    }

    async fn db() -> Db {
        let db = Db::open(scratch_dir("request_log").join("tasks.db"))
            .await
            .unwrap();
        db.migrate().await.unwrap();
        db
    }

    fn meta() -> RequestMeta {
        RequestMeta::new(
            ActivitySource::Mcp,
            Some("test/1".to_string()),
            None,
            "test-instance".to_string(),
        )
    }

    fn record(op: &str, params: Value, now: DateTime<Local>) -> RequestLogRecord {
        RequestLogRecord::new(&meta(), op, params, RequestOutcome::Ok, 12, now)
    }

    #[test]
    fn omits_only_binary_payloads() {
        let raw = json!({
            "title": "keep",
            "description": "secret",
            "patch": {"description": "hidden", "status": "open"},
            "items": [{"body": "comment", "content_base64": "binary"}]
        });
        let prepared = omit_payloads(&raw);
        assert_eq!(prepared["title"], json!("keep"));
        assert_eq!(prepared["description"], json!("secret"));
        assert_eq!(prepared["patch"]["description"], json!("hidden"));
        assert_eq!(prepared["patch"]["status"], json!("open"));
        assert_eq!(prepared["items"][0]["body"], json!("comment"));
        assert_eq!(prepared["items"][0]["content_base64"], json!("<omitted>"));
    }

    #[test]
    fn hashes_key_order_independently_and_ignores_binary_payloads() {
        let left = json!({"b": 2, "description": "one", "content_base64": "a"});
        let right = json!({"description": "one", "content_base64": "b", "b": 2});
        assert_eq!(
            params_hash("tasks_update", &left),
            params_hash("tasks_update", &right)
        );
        let changed = json!({"b": 2, "description": "two", "content_base64": "a"});
        assert_ne!(
            params_hash("tasks_update", &left),
            params_hash("tasks_update", &changed)
        );
        assert_ne!(
            params_hash("tasks_update", &left),
            params_hash("tasks_create", &left)
        );
    }

    #[test]
    fn rejects_unknown_source_and_status() {
        assert!(ActivitySource::try_from("unknown".to_string()).is_err());
        assert!(RequestStatus::try_from("unknown".to_string()).is_err());
        assert_eq!(
            RequestStatus::try_from("error".to_string()).unwrap(),
            RequestStatus::Error
        );
    }

    #[tokio::test]
    async fn records_searches_and_exports_calls() {
        let db = db().await;
        record_request(&db, &record("tasks_list", json!({"limit": 5}), at(4, 1)))
            .await
            .unwrap();
        let failed = RequestLogRecord::new(
            &meta(),
            "tasks_update",
            json!({"task_id": "LOG-1", "description": "private text", "status": "bad"}),
            RequestOutcome::Error {
                kind: "validation".to_string(),
                message: "unknown status".to_string(),
            },
            12,
            at(4, 2),
        );
        record_request(&db, &failed).await.unwrap();

        let filter = RequestLogFilter {
            status: Some(RequestStatus::Error),
            ..RequestLogFilter::default()
        };
        let (limit, offset) = parts(DEFAULT_LIMIT, MAX_LIMIT);
        let page = search_request_log(&db, &filter, limit, offset)
            .await
            .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].op, "tasks_update");
        assert_eq!(page.items[0].context.source, ActivitySource::Mcp);
        assert_eq!(
            page.items[0].context.instance_id.as_deref(),
            Some("test-instance")
        );
        assert_eq!(page.items[0].params["description"], json!("private text"));
        assert_eq!(page.items[0].error_kind.as_deref(), Some("validation"));
        assert_eq!(
            page.items[0].error_message.as_deref(),
            Some("unknown status")
        );

        let (limit, offset) = parts(10_000, 10_000);
        let export = export_request_log(&db, &RequestLogFilter::default(), limit, offset)
            .await
            .unwrap();
        assert_eq!(export.count, 2);
        assert!(export.content.contains("tasks_list"));
        assert!(
            export
                .content
                .lines()
                .all(|line| serde_json::from_str::<Value>(line).is_ok())
        );

        let (limit, offset) = parts(1, MAX_LIMIT);
        let page = search_request_log(&db, &RequestLogFilter::default(), limit, offset)
            .await
            .unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(page.items.len(), 1);
    }

    #[tokio::test]
    async fn stores_the_actor_and_filters_by_it() {
        let db = db().await;
        let mut authored = record("tasks_list", json!({"limit": 5}), at(4, 1));
        authored.context.actor = Some("Alice".to_string());
        record_request(&db, &authored).await.unwrap();
        record_request(&db, &record("tasks_list", json!({}), at(4, 2)))
            .await
            .unwrap();

        let filter = RequestLogFilter {
            actor: Some("Alice".to_string()),
            ..RequestLogFilter::default()
        };
        let (limit, offset) = parts(DEFAULT_LIMIT, MAX_LIMIT);
        let page = search_request_log(&db, &filter, limit, offset)
            .await
            .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].context.actor.as_deref(), Some("Alice"));
        assert_eq!(page.items[0].context.client.as_deref(), Some("test/1"));
    }

    #[tokio::test]
    async fn stores_context_and_filters_by_source_and_instance() {
        let db = db().await;
        let other_meta =
            RequestMeta::new(ActivitySource::Ui, None, None, "other-instance".to_string());
        let other = RequestLogRecord::new(
            &other_meta,
            "tasks_list",
            json!({}),
            RequestOutcome::Ok,
            12,
            at(4, 2),
        );
        record_request(&db, &record("tasks_list", json!({}), at(4, 1)))
            .await
            .unwrap();
        record_request(&db, &other).await.unwrap();

        let (limit, offset) = parts(DEFAULT_LIMIT, MAX_LIMIT);
        let filter = RequestLogFilter {
            source: Some(ActivitySource::Ui),
            ..RequestLogFilter::default()
        };
        let page = search_request_log(&db, &filter, limit, offset)
            .await
            .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].context.source, ActivitySource::Ui);

        let filter = RequestLogFilter {
            instance_id: Some("test-instance".to_string()),
            ..RequestLogFilter::default()
        };
        let page = search_request_log(&db, &filter, limit, offset)
            .await
            .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(
            page.items[0].context.instance_id.as_deref(),
            Some("test-instance")
        );
    }

    #[tokio::test]
    async fn stores_argument_values_but_not_binary_payloads() {
        let db = db().await;
        record_request(
            &db,
            &record(
                "attachments_add",
                json!({"title": "visible", "body": "visible text", "content_base64": "binary"}),
                at(4, 1),
            ),
        )
        .await
        .unwrap();

        let (limit, offset) = parts(DEFAULT_LIMIT, MAX_LIMIT);
        let page = search_request_log(&db, &RequestLogFilter::default(), limit, offset)
            .await
            .unwrap();
        assert_eq!(page.items[0].params["title"], json!("visible"));
        assert_eq!(page.items[0].params["body"], json!("visible text"));
        assert_eq!(page.items[0].params["content_base64"], json!("<omitted>"));
    }

    #[tokio::test]
    async fn prunes_calls_older_than_the_window() {
        let db = db().await;
        record_request(&db, &record("tasks_list", json!({}), at(1, 1)))
            .await
            .unwrap();
        record_request(&db, &record("tasks_list", json!({}), at(20, 1)))
            .await
            .unwrap();

        assert_eq!(prune_request_log(&db, 5, at(20, 1)).await.unwrap(), 1);
        let (limit, offset) = parts(DEFAULT_LIMIT, MAX_LIMIT);
        let page = search_request_log(&db, &RequestLogFilter::default(), limit, offset)
            .await
            .unwrap();
        assert_eq!(page.total, 1);
    }

    async fn insert_raw(db: &Db, source: &str, params: &str) {
        sqlx::query(
            "INSERT INTO request_log (created_at, source, client, actor, instance_id, op, params_hash, params, status, error_kind, error_message, duration_ms)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind("2026-01-04T01:00:00.000Z")
        .bind(source)
        .bind(None::<String>)
        .bind(None::<String>)
        .bind("test-instance")
        .bind("tasks_list")
        .bind("hash")
        .bind(params)
        .bind("ok")
        .bind(None::<String>)
        .bind(None::<String>)
        .bind(1_i64)
        .execute(db.pool())
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn rejects_malformed_stored_json_and_unknown_source() {
        let db = db().await;
        insert_raw(&db, "mcp", "not json").await;
        let (limit, offset) = parts(DEFAULT_LIMIT, MAX_LIMIT);
        assert!(
            search_request_log(&db, &RequestLogFilter::default(), limit, offset)
                .await
                .is_err()
        );

        sqlx::query("DELETE FROM request_log")
            .execute(db.pool())
            .await
            .unwrap();
        insert_raw(&db, "ghost", "{}").await;
        assert!(
            search_request_log(&db, &RequestLogFilter::default(), limit, offset)
                .await
                .is_err()
        );
    }
}
