use std::sync::Arc;

use serde_json::json;
use xboct_log_core::{AppErrorKind, Config, Db, Events, RequestMeta};
use xboct_log_ops::{Ctx, dispatch};

async fn context() -> Ctx {
    let db = Db::open(":memory:").await.unwrap();
    db.migrate().await.unwrap();
    let config =
        Config::from_lookup(|name| (name == "XBOCT_LOG_DB").then(|| ":memory:".to_string()))
            .expect("config");
    Ctx::new(
        Arc::new(db),
        Arc::new(Events::new()),
        Arc::new(config),
        xboct_log_core::Access::local(),
        RequestMeta::fixture(),
    )
}

#[tokio::test]
async fn malformed_ids_are_rejected_before_the_database() {
    let ctx = context().await;
    for (op, input) in [
        ("documents_get", json!({"document_id": "not-an-id"})),
        ("plans_get", json!({"plan_id": "not-an-id"})),
        (
            "tasks_comments_delete",
            json!({"task_id": "LOG-1", "comment_id": "not-a-uuid"}),
        ),
        ("attachments_delete", json!({"attachment_id": "not-a-uuid"})),
    ] {
        let error = dispatch(&ctx, op, input).await.unwrap_err();
        assert_eq!(error.kind(), AppErrorKind::Validation, "{op}: {error}");
    }
}
