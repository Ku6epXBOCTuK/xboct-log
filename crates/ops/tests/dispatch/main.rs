use std::sync::Arc;

use serde_json::json;
use xboct_log_core::{
    ActivitySource, AppErrorKind, Config, DataDir, Db, Entity, Events, RequestMeta,
};
use xboct_log_ops::{Ctx, dispatch, metadata};

async fn context() -> Ctx {
    let db = Db::open(":memory:").await.unwrap();
    db.migrate().await.unwrap();
    let config = Config::from_lookup(DataDir::new(".").unwrap(), |_| None).expect("config");
    Ctx::new(
        Arc::new(db),
        Arc::new(Events::new()),
        Arc::new(config),
        xboct_log_core::Access::local(),
        RequestMeta::fixture(),
    )
}

async fn media_context(media: &std::path::Path) -> Ctx {
    let db = Db::open(":memory:").await.unwrap();
    db.migrate().await.unwrap();
    let config = Config::from_lookup(DataDir::new(media).unwrap(), |_| None).expect("config");
    Ctx::new(
        Arc::new(db),
        Arc::new(Events::new()),
        Arc::new(config),
        xboct_log_core::Access::local(),
        RequestMeta::fixture(),
    )
}

mod batch;
mod catalog;
mod effects;
mod idempotency;
mod pagination;
mod patch;
mod routing;
mod tags;
mod validation;
mod webhooks;
