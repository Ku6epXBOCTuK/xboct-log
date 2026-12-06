use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer};

pub trait Overlay: Sized {
    fn overlay(self, top: Self) -> Self;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PatchField<T> {
    #[default]
    Missing,
    Value(T),
    Null,
}

impl<T> PatchField<T> {
    pub fn value(value: T) -> Self {
        Self::Value(value)
    }

    pub fn from_option(value: Option<T>) -> Self {
        match value {
            Some(value) => Self::Value(value),
            None => Self::Null,
        }
    }

    pub fn from_nested(value: Option<Option<T>>) -> Self {
        match value {
            Some(Some(value)) => Self::Value(value),
            Some(None) => Self::Null,
            None => Self::Missing,
        }
    }

    pub fn is_set(&self) -> bool {
        !matches!(self, Self::Missing)
    }

    pub fn get(&self) -> Option<&T> {
        match self {
            Self::Value(value) => Some(value),
            _ => None,
        }
    }

    pub fn into_option(self) -> Option<T> {
        match self {
            Self::Value(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_ref(&self) -> PatchField<&T> {
        match self {
            Self::Missing => PatchField::Missing,
            Self::Null => PatchField::Null,
            Self::Value(value) => PatchField::Value(value),
        }
    }

    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> PatchField<U> {
        match self {
            Self::Missing => PatchField::Missing,
            Self::Null => PatchField::Null,
            Self::Value(value) => PatchField::Value(f(value)),
        }
    }

    pub fn try_map<U, E>(self, f: impl FnOnce(T) -> Result<U, E>) -> Result<PatchField<U>, E> {
        match self {
            Self::Missing => Ok(PatchField::Missing),
            Self::Null => Ok(PatchField::Null),
            Self::Value(value) => f(value).map(PatchField::Value),
        }
    }
}

impl<T> PatchField<Option<T>> {
    pub fn flatten(self) -> PatchField<T> {
        match self {
            Self::Missing => PatchField::Missing,
            Self::Null => PatchField::Null,
            Self::Value(None) => PatchField::Null,
            Self::Value(Some(value)) => PatchField::Value(value),
        }
    }
}

impl<T> Overlay for PatchField<T> {
    fn overlay(self, top: Self) -> Self {
        match top {
            Self::Missing => self,
            _ => top,
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for PatchField<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(match Option::<T>::deserialize(deserializer)? {
            Some(value) => Self::Value(value),
            None => Self::Null,
        })
    }
}

impl<T: JsonSchema> JsonSchema for PatchField<T> {
    fn schema_name() -> Cow<'static, str> {
        Option::<T>::schema_name()
    }

    fn schema_id() -> Cow<'static, str> {
        Option::<T>::schema_id()
    }

    fn inline_schema() -> bool {
        Option::<T>::inline_schema()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        Option::<T>::json_schema(generator)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[derive(Deserialize)]
    struct Sample {
        #[serde(default)]
        field: PatchField<String>,
    }

    #[test]
    fn distinguishes_missing_null_and_value() {
        let missing: Sample = serde_json::from_value(json!({})).expect("missing");
        assert_eq!(missing.field, PatchField::Missing);
        let null: Sample = serde_json::from_value(json!({"field": null})).expect("null");
        assert_eq!(null.field, PatchField::Null);
        let value: Sample = serde_json::from_value(json!({"field": "x"})).expect("value");
        assert_eq!(value.field, PatchField::Value("x".into()));
    }

    #[test]
    fn overlay_keeps_an_explicit_null_from_the_top() {
        let base = PatchField::Value("base".to_string());
        assert_eq!(
            base.clone().overlay(PatchField::Missing),
            PatchField::Value("base".into())
        );
        assert_eq!(base.overlay(PatchField::Null), PatchField::Null);
        assert_eq!(
            PatchField::<String>::Missing.overlay(PatchField::Value("top".into())),
            PatchField::Value("top".into())
        );
    }
}
