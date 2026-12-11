use schemars::JsonSchema;
use serde::Deserialize;
use xboct_log_core::{DataShape, OpName, Result, data_shape};

use crate::{Ctx, Kind, Op};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShapeInput {}

pub struct DataShapeOp;

impl Op for DataShapeOp {
    const NAME: OpName = OpName::DataShape;
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = false;
    type Input = ShapeInput;
    type Output = DataShape;

    async fn run(ctx: &Ctx, _input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async { data_shape(&ctx.db).await }).await
    }
}
