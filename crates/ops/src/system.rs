use crate::CommandOutcome;
use schemars::JsonSchema;
use serde::Serialize;
use xboct_log_core::{APP_NAME, Result};

use crate::{EmptyInput, Kind};

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    pub ok: bool,
    pub app: &'static str,
    pub version: &'static str,
    pub instance_id: String,
}

pub struct HealthOp;

impl crate::Op for HealthOp {
    const NAME: &'static str = "health";
    const SUMMARY: &'static str = "Report the app name, version and instance id.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = false;

    type Input = EmptyInput;
    type Output = Health;

    async fn run(
        ctx: &mut crate::Call<'_>,
        _input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            Ok(Health {
                ok: true,
                app: APP_NAME,
                version: env!("CARGO_PKG_VERSION"),
                instance_id: ctx.meta.instance_id.clone().unwrap_or_default(),
            })
        })
        .await
    }
}
