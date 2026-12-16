use crate::CommandOutcome;
use schemars::JsonSchema;
use serde::Deserialize;
use xboct_log_core::{DataShape, Result, data_shape};

use crate::{Kind, Op};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShapeInput {}

pub struct DataShapeOp;

impl Op for DataShapeOp {
    const NAME: &'static str = "data_shape";
    const SUMMARY: &'static str = "Read the anonymized data shape: row counts, nulls, length buckets, code-defined values and relations.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = false;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;
    type Input = ShapeInput;
    type Output = DataShape;

    async fn run(
        ctx: &mut crate::Call<'_>,
        _input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async { data_shape(&ctx.db).await }).await
    }
}
