use std::{borrow::Borrow, cmp::Ordering, fmt};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{AppError, MissingEntity};

use super::stable_refs::StableRef;

macro_rules! text_newtype_base {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }

            pub fn into_string(self) -> String {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl Borrow<str> for $name {
            fn borrow(&self) -> &str {
                &self.0
            }
        }

        impl PartialEq<&str> for $name {
            fn eq(&self, other: &&str) -> bool {
                self.0 == *other
            }
        }

        impl PartialEq<$name> for &str {
            fn eq(&self, other: &$name) -> bool {
                *self == other.0
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.to_owned())
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    };
}

macro_rules! text_newtype {
    ($name:ident) => {
        text_newtype_base!($name);

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let raw = String::deserialize(deserializer)?;
                Ok(Self(raw))
            }
        }
    };
    ($name:ident, parse) => {
        text_newtype_base!($name);

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let raw = String::deserialize(deserializer)?;
                Self::parse(&raw).map_err(serde::de::Error::custom)
            }
        }
    };
}

text_newtype!(ProjectId);
text_newtype!(TagName);
text_newtype!(TaskKey, parse);

const ASSIGNEE_NAME_MAX_LENGTH: usize = 120;

text_newtype!(AssigneeName, parse);

impl MissingEntity for ProjectId {
    const ENTITY: &'static str = "project";
}

impl MissingEntity for TagName {
    const ENTITY: &'static str = "tag";
}

impl MissingEntity for TaskKey {
    const ENTITY: &'static str = "task";
}

impl MissingEntity for AssigneeName {
    const ENTITY: &'static str = "assignee";
}

impl ProjectId {
    pub fn generate() -> Self {
        const LENGTH: usize = 8;
        let simple = uuid::Uuid::now_v7().simple().to_string();
        Self(simple[simple.len() - LENGTH..].to_ascii_uppercase())
    }
}

impl AssigneeName {
    pub fn parse(value: &str) -> Result<Self, AppError> {
        let name = value.trim();
        if name.is_empty() {
            return Err(AppError::validation("assignee name is empty"));
        }
        let length = name.chars().count();
        if length > ASSIGNEE_NAME_MAX_LENGTH {
            return Err(AppError::validation(format!(
                "assignee name is too long: {length} characters, max {ASSIGNEE_NAME_MAX_LENGTH}"
            )));
        }
        Ok(Self(name.to_owned()))
    }
}

text_newtype!(DocumentKey);
text_newtype!(PlanKey);
text_newtype!(Prefix);

impl MissingEntity for DocumentKey {
    const ENTITY: &'static str = "document";
}

impl MissingEntity for PlanKey {
    const ENTITY: &'static str = "plan";
}

fn new_uuid_v7() -> String {
    uuid::Uuid::now_v7().to_string()
}

fn parse_uuid(value: &str) -> Result<String, uuid::Error> {
    let parsed = uuid::Uuid::parse_str(value.trim())?;
    Ok(parsed.hyphenated().to_string())
}

macro_rules! uuid_newtype {
    ($name:ident, $label:literal) => {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn generate() -> Self {
                Self(new_uuid_v7())
            }

            pub fn parse(value: &str) -> Result<Self, AppError> {
                parse_uuid(value).map(Self).map_err(|_| {
                    AppError::validation(format!("the {} {value} is not a uuid", $label))
                })
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }

            pub fn into_string(self) -> String {
                self.0
            }
        }

        impl std::str::FromStr for $name {
            type Err = AppError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::parse(value)
            }
        }

        impl TryFrom<String> for $name {
            type Error = AppError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::parse(&value)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let raw = String::deserialize(deserializer)?;
                Self::parse(&raw).map_err(serde::de::Error::custom)
            }
        }

        impl JsonSchema for $name {
            fn schema_name() -> std::borrow::Cow<'static, str> {
                stringify!($name).into()
            }

            fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
                String::json_schema(generator)
            }
        }
    };
}

macro_rules! key_or_uuid {
    ($name:ident, $uuid:ident, $key:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub enum $name {
            Uuid($uuid),
            Key($key),
        }

        impl $name {
            pub fn as_str(&self) -> &str {
                match self {
                    Self::Uuid(id) => id.as_str(),
                    Self::Key(key) => key.as_str(),
                }
            }
        }

        impl TryFrom<&str> for $name {
            type Error = AppError;

            fn try_from(value: &str) -> Result<Self, Self::Error> {
                let raw = value.trim();
                if let Ok(id) = $uuid::parse(raw) {
                    return Ok(Self::Uuid(id));
                }
                Ok(Self::Key($key::parse(raw)?))
            }
        }

        impl TryFrom<String> for $name {
            type Error = AppError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::try_from(value.as_str())
            }
        }

        impl std::str::FromStr for $name {
            type Err = AppError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::try_from(value)
            }
        }

        impl Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let raw = String::deserialize(deserializer)?;
                Self::try_from(raw).map_err(serde::de::Error::custom)
            }
        }

        impl JsonSchema for $name {
            fn schema_name() -> std::borrow::Cow<'static, str> {
                stringify!($name).into()
            }

            fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
                String::json_schema(generator)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(self.as_str())
            }
        }

        impl From<$uuid> for $name {
            fn from(id: $uuid) -> Self {
                Self::Uuid(id)
            }
        }

        impl From<$key> for $name {
            fn from(key: $key) -> Self {
                Self::Key(key)
            }
        }
    };
}

// NOTE: UUIDv7 carries a millisecond timestamp prefix, so ids from different
// writers sort by creation time; there is no counter for ties, because strict
// order comes from created_at + rowid or from the task number.
uuid_newtype!(TaskUuid, "task uuid");
uuid_newtype!(CommentId, "comment id");
uuid_newtype!(AttachmentId, "attachment id");
uuid_newtype!(DocumentId, "document id");
uuid_newtype!(PlanId, "plan id");
uuid_newtype!(PlanNoteId, "plan note id");

impl MissingEntity for TaskUuid {
    const ENTITY: &'static str = "task";
}

impl MissingEntity for CommentId {
    const ENTITY: &'static str = "comment";
}

impl MissingEntity for AttachmentId {
    const ENTITY: &'static str = "attachment";
}

impl MissingEntity for DocumentId {
    const ENTITY: &'static str = "document";
}

impl MissingEntity for PlanId {
    const ENTITY: &'static str = "plan";
}

impl MissingEntity for PlanNoteId {
    const ENTITY: &'static str = "plan note";
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletedAttachmentId(AttachmentId);

impl DeletedAttachmentId {
    pub fn new(id: AttachmentId) -> Self {
        Self(id)
    }
}

impl fmt::Display for DeletedAttachmentId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl MissingEntity for DeletedAttachmentId {
    const ENTITY: &'static str = "deleted attachment";
}

key_or_uuid!(PlanIdRef, PlanId, PlanKey);
key_or_uuid!(DocumentIdRef, DocumentId, DocumentKey);

impl MissingEntity for PlanIdRef {
    const ENTITY: &'static str = "plan";
}

impl MissingEntity for DocumentIdRef {
    const ENTITY: &'static str = "document";
}

fn split_key(value: &str) -> Option<(&str, &str)> {
    let trimmed = value.trim();
    let (prefix, number) = trimmed.rsplit_once('-')?;
    if prefix.is_empty() || number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some((prefix, number))
}

pub(crate) fn fold_task_key_case(value: &str) -> String {
    match split_key(value) {
        Some((prefix, number)) => format!("{}-{number}", prefix.to_ascii_uppercase()),
        None => value.trim().to_owned(),
    }
}

fn parse_prefixed_key(value: &str) -> Result<String, AppError> {
    let Some((prefix, number)) = split_key(value) else {
        return Err(bare_key());
    };
    if !prefix
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        || !prefix
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        || !prefix
            .as_bytes()
            .last()
            .is_some_and(u8::is_ascii_alphanumeric)
        || prefix
            .split('-')
            .any(|part| part.eq_ignore_ascii_case(DocumentKey::MARKER))
    {
        return Err(bare_key());
    }
    Ok(format!("{}-{}", prefix.to_ascii_uppercase(), number))
}

impl TaskKey {
    pub fn parse(value: &str) -> Result<Self, AppError> {
        if let Some(StableRef::Task(target)) = StableRef::parse(value) {
            return Ok(Self(target.task_id()));
        }
        Ok(Self(parse_prefixed_key(value)?))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskOrd(TaskKey);

impl TaskOrd {
    pub fn new(key: TaskKey) -> Self {
        Self(key)
    }

    pub fn into_key(self) -> TaskKey {
        self.0
    }
}

impl Ord for TaskOrd {
    fn cmp(&self, other: &Self) -> Ordering {
        match (split_key(self.0.as_str()), split_key(other.0.as_str())) {
            (Some((prefix, number)), Some((other_prefix, other_number))) => {
                match prefix.cmp(other_prefix) {
                    Ordering::Equal => match (number.parse::<u64>(), other_number.parse::<u64>()) {
                        (Ok(number), Ok(other_number)) => number.cmp(&other_number),
                        _ => number.cmp(other_number),
                    },
                    ordering => ordering,
                }
            }
            _ => self.0.as_str().cmp(other.0.as_str()),
        }
    }
}

impl PartialOrd for TaskOrd {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl DocumentKey {
    pub const MARKER: &'static str = "DOC";

    pub fn parse(value: &str) -> Result<Self, AppError> {
        let trimmed = value.trim();
        if let Some(StableRef::Document(target)) = StableRef::parse(trimmed) {
            return Ok(Self(target.document_id()));
        }
        let invalid = || {
            AppError::validation(format!(
                "Use the document id 'PREFIX-DOC-NUMBER' (e.g. 'BRUL-DOC-1'); '{trimmed}' is not a document id."
            ))
        };
        let (prefix_and_marker, number) = trimmed.rsplit_once('-').ok_or_else(invalid)?;
        let (prefix, marker) = prefix_and_marker.rsplit_once('-').ok_or_else(invalid)?;
        if !marker.eq_ignore_ascii_case(Self::MARKER)
            || number.is_empty()
            || !number.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(invalid());
        }
        let prefix = Prefix::parse(prefix)?;
        Ok(Self(format!(
            "{}-{}-{}",
            prefix.as_str(),
            Self::MARKER,
            number
        )))
    }
}

impl PlanKey {
    pub const PREFIX: &'static str = "PL";

    pub fn parse(value: &str) -> Result<Self, AppError> {
        let key = parse_prefixed_key(value)?;
        match key.split_once('-') {
            Some((prefix, _)) if prefix == Self::PREFIX => Ok(Self(key)),
            _ => Err(AppError::validation(format!(
                "Use the plan id 'PL-NUMBER' (e.g. 'PL-1'); '{key}' is not a plan id."
            ))),
        }
    }

    pub fn number(&self) -> Result<i64, AppError> {
        let (_, number) = self
            .0
            .split_once('-')
            .ok_or_else(|| AppError::validation("a plan id must have a number"))?;
        number.parse::<i64>().map_err(|_| {
            AppError::validation(format!("the plan number in '{}' is too large", self.0))
        })
    }
}

fn bare_key() -> AppError {
    AppError::validation(
        "Use the full 'PREFIX-NUMBER' id (e.g. 'LOG-82'): a bare number is unique only inside a project.",
    )
}

impl Prefix {
    pub fn parse(value: &str) -> Result<Self, AppError> {
        let normalized = value.trim().to_ascii_uppercase();
        let (base, suffix) = normalized.split_once("-ARCH").unwrap_or((&normalized, ""));
        let valid_base = !base.is_empty()
            && base.len() <= 6
            && base.bytes().all(|byte| byte.is_ascii_alphanumeric());
        let valid_suffix = suffix.is_empty()
            || (!suffix.starts_with('0') && suffix.bytes().all(|byte| byte.is_ascii_digit()));
        if !valid_base || !valid_suffix {
            return Err(AppError::validation(
                "prefix must be 1-6 uppercase letters or digits, optionally followed by -ARCHn",
            ));
        }
        Ok(Self(normalized))
    }
}

impl TagName {
    pub fn normalized(value: &str) -> Self {
        Self(value.trim().to_lowercase())
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct ScopeId(i64);

impl ScopeId {
    pub fn new(value: i64) -> Self {
        Self(value)
    }

    pub fn get(self) -> i64 {
        self.0
    }
}

impl From<i64> for ScopeId {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<ScopeId> for i64 {
    fn from(value: ScopeId) -> Self {
        value.0
    }
}

impl std::fmt::Display for ScopeId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl MissingEntity for ScopeId {
    const ENTITY: &'static str = "scope";
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct Seq(i64);

impl Seq {
    pub fn new(value: i64) -> Self {
        Self(value)
    }

    pub fn get(self) -> i64 {
        self.0
    }
}

impl From<i64> for Seq {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<Seq> for i64 {
    fn from(value: Seq) -> Self {
        value.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_task_keys() {
        assert_eq!(TaskKey::parse("log-82").unwrap().as_str(), "LOG-82");
        assert_eq!(
            TaskKey::parse("twivil-arch1-7").unwrap().as_str(),
            "TWIVIL-ARCH1-7"
        );
        assert!(TaskKey::parse("82").is_err());
        assert!(TaskKey::parse("LOG-").is_err());
        assert!(TaskKey::parse("LOG-x").is_err());
        assert!(TaskKey::parse("log -1").is_err());
        assert!(TaskKey::parse("LOG-DOC-1").is_err());
    }

    #[test]
    fn folds_task_key_case_without_validation() {
        assert_eq!(fold_task_key_case(" log-82 "), "LOG-82");
        assert_eq!(fold_task_key_case("log -1"), "LOG -1");
        assert_eq!(fold_task_key_case("82"), "82");
    }

    #[test]
    fn rejects_malformed_task_keys_on_deserialize() {
        let parsed: TaskKey = serde_json::from_value(serde_json::json!("log-82")).unwrap();
        assert_eq!(parsed.as_str(), "LOG-82");
        assert!(serde_json::from_value::<TaskKey>(serde_json::json!("log -1")).is_err());
        assert!(serde_json::from_value::<TaskKey>(serde_json::json!("LOG-DOC-1")).is_err());
    }

    #[test]
    fn task_and_document_keys_are_disjoint() {
        assert_eq!(TaskKey::parse("log-82").unwrap().as_str(), "LOG-82");
        assert!(TaskKey::parse("LOG-DOC-1").is_err());
        assert_eq!(
            DocumentKey::parse(" brul-doc-1 ").unwrap().as_str(),
            "BRUL-DOC-1"
        );
        assert!(DocumentKey::parse("BRUL-1").is_err());
        assert_eq!(
            DocumentKey::parse("twivil-arch1-doc-7").unwrap().as_str(),
            "TWIVIL-ARCH1-DOC-7"
        );
        assert!(DocumentKey::parse("BRUL-DOC-1-2").is_err());
        assert!(DocumentKey::parse("BRUL-NOTE-1").is_err());
        assert!(DocumentKey::parse("BRUL-DOC-x").is_err());
        assert!(DocumentKey::parse("BRUL-DOC-").is_err());
        assert!(DocumentKey::parse("-DOC-1").is_err());
    }

    #[test]
    fn parses_plan_keys() {
        assert_eq!(PlanKey::parse(" pl-1 ").unwrap().as_str(), "PL-1");
        assert_eq!(PlanKey::parse("PL-42").unwrap().number().unwrap(), 42);
        assert_eq!(
            PlanKey::parse("1").unwrap_err().kind(),
            crate::AppErrorKind::Validation
        );
        assert!(PlanKey::parse("LOG-1").is_err());
    }

    #[test]
    fn normalizes_tags_and_prefixes() {
        assert_eq!(TagName::normalized("  Bug ").as_str(), "bug");
        assert_eq!(Prefix::parse("ab1").unwrap().as_str(), "AB1");
        assert_eq!(
            Prefix::parse("twivil-arch1").unwrap().as_str(),
            "TWIVIL-ARCH1"
        );
        assert!(Prefix::parse("toolong").is_err());
        assert!(Prefix::parse("TWIVIL-ARCH0").is_err());
        assert!(Prefix::parse("TWIVIL-ARCH1-ARCH2").is_err());
    }

    #[test]
    fn keeps_json_transparent() {
        let key: TaskKey = serde_json::from_value(serde_json::json!("LOG-1")).unwrap();
        assert_eq!(
            serde_json::to_value(&key).unwrap(),
            serde_json::json!("LOG-1")
        );
        let scope: ScopeId = serde_json::from_value(serde_json::json!(7)).unwrap();
        assert_eq!(scope.get(), 7);
    }

    #[test]
    fn entity_ids_normalize_uuids() {
        let raw = "019a5f7c-9c4b-7a11-8f1e-3b0c1d2e4f50";
        assert_eq!(
            AttachmentId::parse(&raw.to_ascii_uppercase())
                .unwrap()
                .as_str(),
            raw
        );
        assert!(CommentId::parse("not-a-uuid").is_err());
    }

    #[test]
    fn uuid_ids_validate_at_the_boundary() {
        let raw = "019a5f7c-9c4b-7a11-8f1e-3b0c1d2e4f50";
        let parsed: CommentId = raw.parse().unwrap();
        assert_eq!(parsed.as_str(), raw);
        assert_eq!(CommentId::try_from(raw.to_owned()).unwrap(), parsed);
        assert_eq!(
            serde_json::to_value(&parsed).unwrap(),
            serde_json::json!(raw)
        );
        let error = serde_json::from_value::<CommentId>(serde_json::json!("not-a-uuid"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("comment id"), "{error}");
    }

    #[test]
    fn refs_accept_a_uuid_or_a_human_key() {
        let raw = "019a5f7c-9c4b-7a11-8f1e-3b0c1d2e4f50";
        assert_eq!(
            PlanIdRef::try_from(raw).unwrap(),
            PlanIdRef::Uuid(PlanId::parse(raw).unwrap())
        );
        assert_eq!(
            PlanIdRef::try_from(" pl-1 ").unwrap(),
            PlanIdRef::Key(PlanKey::parse("PL-1").unwrap())
        );
        assert_eq!(
            DocumentIdRef::try_from(" brul-doc-1 ").unwrap(),
            DocumentIdRef::Key(DocumentKey::parse("BRUL-DOC-1").unwrap())
        );
        assert!("nonsense".parse::<PlanIdRef>().is_err());
        assert!("BRUL-1".parse::<DocumentIdRef>().is_err());
        assert_eq!(
            serde_json::to_value(PlanIdRef::try_from("PL-1").unwrap()).unwrap(),
            serde_json::json!("PL-1")
        );
    }
}
