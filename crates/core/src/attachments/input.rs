use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::media::{AttachmentFormat, attachment_format};
use crate::{AppError, Result};

use super::MAX_ATTACHMENT_SIZE;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AttachmentName {
    value: String,
    format: AttachmentFormat,
}

impl AttachmentName {
    pub(crate) fn parse(value: &str) -> Result<Self> {
        let format = attachment_format(value).ok_or_else(|| {
            AppError::validation(format!("the file type of {value} is not supported"))
        })?;
        Ok(Self {
            value: value.to_owned(),
            format,
        })
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.value
    }

    pub(crate) fn format(&self) -> AttachmentFormat {
        self.format
    }
}

impl Serialize for AttachmentName {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for AttachmentName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AttachmentData(Vec<u8>);

impl AttachmentData {
    pub(crate) fn new(value: Vec<u8>) -> Result<Self> {
        if value.is_empty() {
            return Err(AppError::validation("the file is empty"));
        }
        if value.len() as u64 > MAX_ATTACHMENT_SIZE {
            let megabytes = (value.len() as f64 / 1024.0 / 1024.0).round() as i64;
            return Err(AppError::validation(format!(
                "the file is too large: {megabytes} MB, the limit is 20 MB"
            )));
        }
        Ok(Self(value))
    }

    pub(crate) fn from_base64(value: &str) -> Result<Self> {
        let data = STANDARD
            .decode(value)
            .map_err(|_| AppError::validation("the content is not valid base64"))?;
        Self::new(data)
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl Serialize for AttachmentData {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(self.as_bytes()))
    }
}

impl<'de> Deserialize<'de> for AttachmentData {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::from_base64(&raw).map_err(serde::de::Error::custom)
    }
}
