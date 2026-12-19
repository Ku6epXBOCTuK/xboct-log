use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use xboct_log_core::{AppError, CommandOutcome, OpsError, Result};

use crate::{Call, Kind, Op, OpScope, registry};

const MAX_CALLS: usize = 32;
const META_TOOLS: [&str; 3] = [
    "xboct_log_call",
    "xboct_log_tool_description",
    "xboct_log_batch",
];

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepRef {
    #[serde(rename = "$ref")]
    #[schemars(description = "An earlier step result: <step index>.<field path>.")]
    pub path: String,
}

#[derive(Debug, JsonSchema)]
#[schemars(untagged)]
pub enum StepArg {
    Ref(StepRef),
    Literal(Value),
}

impl<'de> Deserialize<'de> for StepArg {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        if value
            .as_object()
            .is_some_and(|item| item.contains_key("$ref"))
        {
            return serde_json::from_value::<StepRef>(value)
                .map(StepArg::Ref)
                .map_err(serde::de::Error::custom);
        }
        Ok(StepArg::Literal(value))
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchCall {
    #[schemars(description = "The exact name of a tool.")]
    pub tool: String,
    #[schemars(description = "Arguments of that tool; $ref objects are replaced before the call.")]
    pub args: Value,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchInput {
    #[schemars(description = "Steps run in one transaction, in order.")]
    pub calls: Vec<BatchCall>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BatchOutput {
    pub items: Vec<Value>,
}

pub struct XboctLogBatch;

impl Op for XboctLogBatch {
    const NAME: &'static str = "xboct_log_batch";
    const SUMMARY: &'static str =
        "Run several tool calls in one transaction with references to earlier results.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = false;
    const SCOPE: OpScope = OpScope::State;

    type Input = BatchInput;
    type Output = BatchOutput;

    async fn run(call: &mut Call<'_>, input: Self::Input) -> Result<CommandOutcome<Self::Output>> {
        Ok(CommandOutcome::plain(run_batch(call, input).await?))
    }
}

fn error_at(index: usize, tool: &str, error: AppError) -> AppError {
    AppError::batch_step(index, tool, error)
}

fn parse_ref(path: &str, current: usize) -> Result<(usize, Vec<&str>)> {
    let (step, tail) = path.split_once('.').unwrap_or((path, ""));
    let index: usize = step.parse().map_err(|_| {
        AppError::from(OpsError::RefStepNotNumber {
            path: path.to_string(),
        })
    })?;
    if index >= current {
        return Err(OpsError::RefStepNotEarlier { index, current }.into());
    }
    let segments: Vec<&str> = if tail.is_empty() {
        Vec::new()
    } else {
        tail.split('.').collect()
    };
    if segments.iter().any(|segment| segment.is_empty()) {
        return Err(OpsError::RefEmptyPath {
            path: path.to_string(),
        }
        .into());
    }
    Ok((index, segments))
}

fn validate_args(value: &Value) -> Result<()> {
    match value {
        Value::Object(item) if item.contains_key("$ref") => {
            let argument: StepArg = serde_json::from_value(value.clone()).map_err(|error| {
                AppError::from(OpsError::RefInvalid {
                    detail: error.to_string(),
                })
            })?;
            if let StepArg::Ref(reference) = argument {
                parse_ref(&reference.path, usize::MAX)?;
            }
        }
        Value::Object(item) => {
            for child in item.values() {
                validate_args(child)?;
            }
        }
        Value::Array(items) => {
            for child in items {
                validate_args(child)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn follow<'a>(root: &'a Value, segments: &[&str], path: &str) -> Result<&'a Value> {
    let mut current = root;
    for segment in segments {
        current = match current {
            Value::Object(item) => item.get(*segment).ok_or_else(|| {
                AppError::from(OpsError::RefNoField {
                    path: path.to_string(),
                    segment: segment.to_string(),
                })
            })?,
            Value::Array(items) => {
                let index: usize = segment.parse().map_err(|_| {
                    AppError::from(OpsError::RefNotArrayIndex {
                        path: path.to_string(),
                        segment: segment.to_string(),
                    })
                })?;
                items.get(index).ok_or_else(|| {
                    AppError::from(OpsError::RefIndexOutOfRange {
                        path: path.to_string(),
                        index,
                    })
                })?
            }
            _ => {
                return Err(OpsError::RefScalar {
                    path: path.to_string(),
                }
                .into());
            }
        };
    }
    Ok(current)
}

fn resolve_refs(value: &mut Value, results: &[Value], current: usize) -> Result<()> {
    match value {
        Value::Object(item) if item.contains_key("$ref") => {
            let argument: StepArg = serde_json::from_value(value.clone()).map_err(|error| {
                AppError::from(OpsError::RefInvalid {
                    detail: error.to_string(),
                })
            })?;
            if let StepArg::Ref(reference) = argument {
                let (index, segments) = parse_ref(&reference.path, current)?;
                *value = follow(&results[index], &segments, &reference.path)?.clone();
            }
        }
        Value::Object(item) => {
            for child in item.values_mut() {
                resolve_refs(child, results, current)?;
            }
        }
        Value::Array(items) => {
            for child in items {
                resolve_refs(child, results, current)?;
            }
        }
        _ => {}
    }
    Ok(())
}

async fn run_batch(call: &mut Call<'_>, input: BatchInput) -> Result<BatchOutput> {
    if input.calls.is_empty() || input.calls.len() > MAX_CALLS {
        return Err(OpsError::BatchCallsOutOfRange { max: MAX_CALLS }.into());
    }
    let mut plans = Vec::with_capacity(input.calls.len());
    for (index, step) in input.calls.iter().enumerate() {
        if META_TOOLS.contains(&step.tool.as_str()) {
            return Err(error_at(
                index,
                &step.tool,
                AppError::from(OpsError::ToolNotAllowed {
                    tool: step.tool.clone(),
                }),
            ));
        }
        let op = registry::operation(&step.tool).ok_or_else(|| {
            error_at(
                index,
                &step.tool,
                AppError::from(OpsError::UnknownOperation {
                    tool: step.tool.clone(),
                }),
            )
        })?;
        if !op.info.mcp || op.info.scope != OpScope::State {
            return Err(error_at(
                index,
                &step.tool,
                AppError::from(OpsError::ToolNotAllowed {
                    tool: step.tool.clone(),
                }),
            ));
        }
        validate_args(&step.args).map_err(|error| error_at(index, &step.tool, error))?;
        plans.push(op);
    }

    call.tx()?;
    let mut results = Vec::with_capacity(plans.len());
    for (index, (step, op)) in input.calls.iter().zip(plans).enumerate() {
        let mut args = step.args.clone();
        if let Err(error) = resolve_refs(&mut args, &results, index) {
            let error = error_at(index, &step.tool, error);
            call.rollback().await?;
            return Err(error);
        }
        match (op.invoke_in)(call, args).await {
            Ok(value) => results.push(value),
            Err(error) => {
                let error = error_at(index, &step.tool, error);
                call.rollback().await?;
                return Err(error);
            }
        }
    }
    Ok(BatchOutput { items: results })
}
