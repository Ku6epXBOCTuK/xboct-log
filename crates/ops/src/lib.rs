#![forbid(unsafe_code)]

pub mod batch;
mod effects;
pub mod entities;
mod framework;
mod middleware;
mod pipeline;
pub mod records;
mod registry;
pub mod schema;
pub mod validation;

pub use framework::*;
pub use registry::{
    DOCUMENTED_NAMES, OperationSchema, dispatch, is_command, metadata, operation_schema,
    tool_schema,
};
