use crate::{AssetError, AssetMetadata, AudioFormat};
use std::fs::File;
use std::io::Read;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AssetFormat {
    Png,
    Audio(AudioFormat),
}

impl AssetFormat {
    pub(crate) fn for_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match extension.as_str() {
            "png" => Self::Png,
            "wav" => Self::Audio(AudioFormat::Wav),
            "ogg" => Self::Audio(AudioFormat::Ogg),
            "mp3" => Self::Audio(AudioFormat::Mp3),
            "flac" => Self::Audio(AudioFormat::Flac),
            _ => return None,
        })
    }

    pub(crate) fn read_metadata(self, path: &Path) -> Result<AssetMetadata, AssetError> {
        let mut header = Vec::new();
        let file = File::open(path).map_err(|error| AssetError::io(path, error))?;
        let byte_len = file
            .metadata()
            .map_err(|error| AssetError::io(path, error))?
            .len();
        file.take(33)
            .read_to_end(&mut header)
            .map_err(|error| AssetError::io(path, error))?;

        match self {
            Self::Png => png_metadata(&header),
            Self::Audio(format) => valid_audio_header(format, &header)
                .then_some(AssetMetadata::Audio { format, byte_len }),
        }
        .ok_or_else(|| AssetError::InvalidFormat(path.to_path_buf()))
    }
}

pub fn validate_png(path: &Path) -> Result<(), AssetError> {
    if AssetFormat::for_path(path) != Some(AssetFormat::Png) {
        return Err(AssetError::UnsupportedFormat(path.to_path_buf()));
    }
    AssetFormat::Png.read_metadata(path).map(|_| ())
}

fn png_metadata(header: &[u8]) -> Option<AssetMetadata> {
    if header.len() < 33 || !header.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR") {
        return None;
    }
    let width = u32::from_be_bytes(header[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(header[20..24].try_into().ok()?);
    let bit_depth = header[24];
    let color_type = header[25];
    (width != 0 && height != 0 && matches!(color_type, 0 | 2 | 3 | 4 | 6)).then_some(
        AssetMetadata::Texture2d {
            width,
            height,
            bit_depth,
            color_type,
        },
    )
}

fn valid_audio_header(format: AudioFormat, header: &[u8]) -> bool {
    match format {
        AudioFormat::Wav => header.starts_with(b"RIFF") && header.get(8..12) == Some(b"WAVE"),
        AudioFormat::Ogg => header.starts_with(b"OggS"),
        AudioFormat::Flac => header.starts_with(b"fLaC"),
        AudioFormat::Mp3 => {
            header.starts_with(b"ID3")
                || matches!(header, [0xff, second, ..] if second & 0xe0 == 0xe0)
        }
    }
}
