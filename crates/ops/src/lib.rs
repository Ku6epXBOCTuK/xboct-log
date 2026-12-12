#![forbid(unsafe_code)]

mod effects;
pub mod entities;
mod framework;
mod middleware;
mod pipeline;
pub mod records;
mod registry;
pub mod schema;
pub mod system;
pub mod validation;

pub(crate) use framework::merge_patch;
pub use framework::*;
pub use registry::{DOCUMENTED_NAMES, dispatch, metadata, operation_schema, tool_schema};
