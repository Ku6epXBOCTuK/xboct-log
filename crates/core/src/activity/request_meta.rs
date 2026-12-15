use schemars::JsonSchema;
use serde::Serialize;
use sqlx::FromRow;

use super::ActivitySource;
use crate::Actor;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestMeta {
    pub source: ActivitySource,
    pub client: Option<String>,
    pub actor: Option<Actor>,
    pub instance_id: String,
}

impl RequestMeta {
    pub fn new(
        source: ActivitySource,
        client: Option<String>,
        actor: Option<Actor>,
        instance_id: String,
    ) -> Self {
        Self {
            source,
            client,
            actor,
            instance_id,
        }
    }

    pub fn fixture() -> Self {
        Self::new(ActivitySource::Ui, None, None, "test-instance".to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema, FromRow)]
pub struct LoggedContext {
    #[sqlx(try_from = "String")]
    pub source: ActivitySource,
    pub client: Option<String>,
    pub actor: Option<String>,
    pub instance_id: Option<String>,
}

impl LoggedContext {
    pub const FIELDS: [&'static str; 4] = ["source", "client", "actor", "instance_id"];

    pub fn select_columns() -> String {
        Self::FIELDS.join(", ")
    }
}

impl From<&RequestMeta> for LoggedContext {
    fn from(meta: &RequestMeta) -> Self {
        let RequestMeta {
            source,
            client,
            actor,
            instance_id,
        } = meta;
        Self {
            source: *source,
            client: client.clone(),
            actor: actor.as_ref().map(|actor| actor.name.clone()),
            instance_id: Some(instance_id.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn published_fields_cover_the_whole_context() {
        let value = serde_json::to_value(LoggedContext::from(&RequestMeta::fixture())).unwrap();
        let mut serialized: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        serialized.sort_unstable();
        let mut published = LoggedContext::FIELDS.to_vec();
        published.sort_unstable();
        assert_eq!(serialized, published);
    }
}
