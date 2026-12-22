mod error;
mod format;
mod registry;

pub use error::AssetError;
pub use format::validate_png;
pub use registry::{
    is_legacy_texture_path, resolve_legacy_texture_path, AssetRecord, AssetRegistry,
};

use serde::{Deserialize, Deserializer, Serialize};
use std::fmt;
use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct AssetId(String);

impl AssetId {
    pub fn new(id: impl Into<String>) -> Result<Self, AssetError> {
        let id = id.into();
        if id.is_empty() {
            return Err(AssetError::EmptyId);
        }
        Ok(Self(id))
    }

    pub fn generate() -> Self {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let seed = (
            SystemTime::now(),
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed),
        );
        let high = RandomState::new().hash_one(seed);
        let low = RandomState::new().hash_one(seed);
        Self(format!("asset-{high:016x}{low:016x}"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AssetId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for AssetId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum AssetKind {
    Texture2d,
    Audio,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum AudioFormat {
    Wav,
    Ogg,
    Mp3,
    Flac,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum AssetMetadata {
    Texture2d {
        width: u32,
        height: u32,
        bit_depth: u8,
        color_type: u8,
    },
    Audio {
        format: AudioFormat,
        byte_len: u64,
    },
}

impl AssetMetadata {
    fn kind(&self) -> AssetKind {
        match self {
            Self::Texture2d { .. } => AssetKind::Texture2d,
            Self::Audio { .. } => AssetKind::Audio,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AssetSidecar {
    pub schema_version: u32,
    pub id: AssetId,
    pub kind: AssetKind,
    pub metadata: AssetMetadata,
}

impl AssetSidecar {
    pub const SCHEMA_VERSION: u32 = 1;

    pub fn from_ron(source: &str) -> Result<Self, AssetError> {
        let sidecar: Self =
            ron::from_str(source).map_err(|error| AssetError::SidecarDecode(Box::new(error)))?;
        sidecar.validate_version()?;
        Ok(sidecar)
    }

    pub fn to_ron(&self) -> Result<String, AssetError> {
        self.validate_version()?;
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(AssetError::SidecarEncode)
    }

    fn validate_version(&self) -> Result<(), AssetError> {
        if self.schema_version == Self::SCHEMA_VERSION {
            Ok(())
        } else {
            Err(AssetError::UnsupportedSchemaVersion(self.schema_version))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn generated_ids_are_distinct_and_round_trip_through_ron() {
        let ids: HashSet<_> = (0..256).map(|_| AssetId::generate()).collect();
        assert_eq!(ids.len(), 256);
        for id in ids {
            assert_eq!(id.as_str().len(), 38);
            assert!(id.to_string().starts_with("asset-"));
            let encoded = ron::to_string(&id).unwrap();
            assert_eq!(ron::from_str::<AssetId>(&encoded).unwrap(), id);
        }
    }

    #[test]
    fn cannot_construct_or_deserialize_an_empty_id() {
        assert!(matches!(AssetId::new(""), Err(AssetError::EmptyId)));
        assert!(ron::from_str::<AssetId>(r#""""#).is_err());
    }

    #[test]
    fn malformed_ron_returns_a_decode_error() {
        assert!(matches!(
            AssetSidecar::from_ron("(schema_version: true)"),
            Err(AssetError::SidecarDecode(_))
        ));
    }
}
