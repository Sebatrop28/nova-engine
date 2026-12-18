use crate::AssetId;
use std::error::Error;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum AssetError {
    EmptyId,
    InvalidPath(PathBuf),
    UnsupportedFormat(PathBuf),
    InvalidFormat(PathBuf),
    DestinationExists(PathBuf),
    DuplicateId {
        id: AssetId,
        first: String,
        second: String,
    },
    UnsupportedSchemaVersion(u32),
    SidecarDecode(Box<ron::error::SpannedError>),
    SidecarEncode(ron::Error),
    Io {
        path: PathBuf,
        source: io::Error,
    },
    MoveRollback {
        sidecar: Box<AssetError>,
        rollback: Box<AssetError>,
    },
}

impl AssetError {
    pub(crate) fn io(path: &Path, source: io::Error) -> Self {
        Self::Io {
            path: path.to_path_buf(),
            source,
        }
    }
}

impl fmt::Display for AssetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyId => f.write_str("asset ID cannot be empty"),
            Self::InvalidPath(path) => write!(f, "invalid asset path: {}", path.display()),
            Self::UnsupportedFormat(path) => {
                write!(f, "unsupported asset format: {}", path.display())
            }
            Self::InvalidFormat(path) => write!(f, "invalid asset header: {}", path.display()),
            Self::DestinationExists(path) => {
                write!(f, "asset move destination exists: {}", path.display())
            }
            Self::DuplicateId { id, first, second } => {
                write!(f, "duplicate asset ID {id} for {first} and {second}")
            }
            Self::UnsupportedSchemaVersion(version) => {
                write!(f, "unsupported asset sidecar schema version {version}")
            }
            Self::SidecarDecode(error) => write!(f, "invalid asset sidecar RON: {error}"),
            Self::SidecarEncode(error) => write!(f, "could not serialize asset sidecar: {error}"),
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::MoveRollback { sidecar, rollback } => {
                write!(
                    f,
                    "sidecar move failed ({sidecar}); asset rollback failed ({rollback})"
                )
            }
        }
    }
}

impl Error for AssetError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::SidecarDecode(error) => Some(error.as_ref()),
            Self::SidecarEncode(error) => Some(error),
            Self::MoveRollback { sidecar, .. } => Some(sidecar.as_ref()),
            _ => None,
        }
    }
}
