use crate::{ActivitySource, Actor};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestMeta {
    pub source: ActivitySource,
    pub client: Option<String>,
    pub actor: Option<Actor>,
    pub instance_id: Option<String>,
}

impl Default for RequestMeta {
    fn default() -> Self {
        Self {
            source: ActivitySource::Ui,
            client: None,
            actor: None,
            instance_id: None,
        }
    }
}
