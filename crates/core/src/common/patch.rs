use serde::Deserialize;

pub trait Overlay: Sized {
    fn overlay(self, top: Self) -> Self;
}

// NOTE: JSON null must stay Some(None); serde maps it to the same None as a missing field.
pub(crate) fn deserialize_patch_field<'de, D, T>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}
