use nova_assets::{
    AssetError, AssetId, AssetKind, AssetMetadata, AssetRegistry, AssetSidecar, AudioFormat,
};
use std::fs;
use std::path::{Path, PathBuf};

const PNG: &[u8] =
    b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x02\0\0\0\x03\x08\x06\0\0\0\xb9\xea\xde\x81\
      \0\0\0\x0bIDAT\x78\x9c\x63\x60\xc0\x09\0\0\x1b\0\x01\xca\x3c\x4a\x0d\
      \0\0\0\0IEND\xae\x42\x60\x82";
const WAV: &[u8] =
    b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\0\0\0\0";

struct AssetsDir(PathBuf);

impl AssetsDir {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("nova-assets-{}", AssetId::generate()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, relative: &str, bytes: &[u8]) {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn sidecar(&self, relative: &str) -> AssetSidecar {
        let source = fs::read_to_string(self.0.join(format!("{relative}.meta.ron"))).unwrap();
        AssetSidecar::from_ron(&source).unwrap()
    }
}

impl Drop for AssetsDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn imports_png_and_writes_versioned_ron_sidecar() {
    let assets = AssetsDir::new();
    assets.write("textures/sprite.PNG", PNG);
    let registry = AssetRegistry::import_dir(assets.path()).unwrap();
    let id = registry.id_for_path("textures/sprite.PNG").unwrap();
    let record = registry.get(id).unwrap();
    assert_eq!(registry.len(), 1);
    assert_eq!(registry.records().next(), Some(record));
    assert_eq!(registry.path_of(id), Some("textures/sprite.PNG"));
    assert_eq!(record.kind, AssetKind::Texture2d);
    assert_eq!(
        record.metadata,
        AssetMetadata::Texture2d {
            width: 2,
            height: 3,
            bit_depth: 8,
            color_type: 6,
        }
    );
    assert_eq!(
        assets.sidecar("textures/sprite.PNG"),
        AssetSidecar {
            schema_version: 1,
            id: id.clone(),
            kind: record.kind,
            metadata: record.metadata.clone(),
        }
    );
}

#[test]
fn rejects_non_png_and_malformed_ihdr() {
    let assets = AssetsDir::new();
    let mut bad_length = PNG.to_vec();
    bad_length[11] = 12;
    let mut bad_type = PNG.to_vec();
    bad_type[12] = b'X';
    let mut zero_width = PNG.to_vec();
    zero_width[16..20].fill(0);
    let mut zero_height = PNG.to_vec();
    zero_height[20..24].fill(0);
    let mut bad_color = PNG.to_vec();
    bad_color[25] = 5;
    for bytes in [
        &b"not a PNG"[..],
        &PNG[..25],
        &bad_length,
        &bad_type,
        &zero_width,
        &zero_height,
        &bad_color,
    ] {
        assets.write("broken.png", bytes);
        assert!(matches!(
            AssetRegistry::import_file(assets.path(), "broken.png"),
            Err(AssetError::InvalidFormat(_))
        ));
        assert!(!assets.path().join("broken.png.meta.ron").exists());
    }
}

#[test]
fn imports_all_supported_audio_headers() {
    let assets = AssetsDir::new();
    for (name, bytes, format) in [
        ("sound.wav", WAV, AudioFormat::Wav),
        ("sound.ogg", &b"OggS\0"[..], AudioFormat::Ogg),
        ("sound.flac", &b"fLaC\0"[..], AudioFormat::Flac),
        ("tagged.mp3", &b"ID3\x04"[..], AudioFormat::Mp3),
        ("frame.mp3", &b"\xff\xfb"[..], AudioFormat::Mp3),
    ] {
        assets.write(name, bytes);
        let record = AssetRegistry::import_file(assets.path(), name).unwrap();
        assert_eq!(record.kind, AssetKind::Audio);
        assert_eq!(
            record.metadata,
            AssetMetadata::Audio {
                format,
                byte_len: bytes.len() as u64,
            }
        );
        assert_eq!(assets.sidecar(name).id, record.id);
    }
    assert_eq!(AssetRegistry::import_dir(assets.path()).unwrap().len(), 5);
}

#[test]
fn rejects_corrupt_audio_headers() {
    let assets = AssetsDir::new();
    for (name, bytes) in [
        ("sound.wav", &b"RIFF\0\0\0\0AVI "[..]),
        ("sound.ogg", &b"Ogg"[..]),
        ("sound.flac", &b"fLa"[..]),
        ("sound.mp3", &b"\xff\x1b"[..]),
    ] {
        assets.write(name, bytes);
        assert!(matches!(
            AssetRegistry::import_file(assets.path(), name),
            Err(AssetError::InvalidFormat(_))
        ));
        assert!(!assets.path().join(format!("{name}.meta.ron")).exists());
    }
}

#[test]
fn refreshes_changed_metadata_without_replacing_id() {
    let assets = AssetsDir::new();
    assets.write("sound.wav", WAV);
    let original = AssetRegistry::import_dir(assets.path()).unwrap();
    let id = original.id_for_path("sound.wav").unwrap();
    let mut longer = WAV.to_vec();
    longer.extend_from_slice(&[0; 16]);
    assets.write("sound.wav", &longer);

    let imported = AssetRegistry::import_dir(assets.path()).unwrap();
    let current = imported.get(id).unwrap();
    assert_eq!(imported.id_for_path("sound.wav"), Some(id));
    assert_eq!(
        current.metadata,
        AssetMetadata::Audio {
            format: AudioFormat::Wav,
            byte_len: longer.len() as u64,
        }
    );
    assert_eq!(assets.sidecar("sound.wav").id, *id);
    assert_eq!(assets.sidecar("sound.wav").metadata, current.metadata);
}

#[test]
fn registry_move_preserves_references_and_creates_parent_directories() {
    let assets = AssetsDir::new();
    assets.write("sprite.png", PNG);
    let mut registry = AssetRegistry::import_dir(assets.path()).unwrap();
    let id = registry.id_for_path("sprite.png").unwrap().clone();
    assert_eq!(
        registry
            .move_asset(assets.path(), "sprite.png", "art/characters/hero.png")
            .unwrap(),
        id
    );
    assert!(!assets.path().join("sprite.png").exists());
    assert!(!assets.path().join("sprite.png.meta.ron").exists());
    assert_eq!(assets.sidecar("art/characters/hero.png").id, id);
    assert_eq!(registry.len(), 1);
    assert_eq!(registry.path_of(&id), Some("art/characters/hero.png"));
    assert_eq!(registry.id_for_path("sprite.png"), None);
    let fresh = AssetRegistry::import_dir(assets.path()).unwrap();
    assert_eq!(fresh.get(&id), registry.get(&id));
}

#[test]
fn manual_rename_and_move_keep_id_when_sidecar_moves_with_file() {
    let assets = AssetsDir::new();
    assets.write("sound.wav", WAV);
    let original = AssetRegistry::import_file(assets.path(), "sound.wav").unwrap();
    fs::create_dir(assets.path().join("audio")).unwrap();
    for suffix in ["", ".meta.ron"] {
        fs::rename(
            assets.path().join(format!("sound.wav{suffix}")),
            assets.path().join(format!("audio/impact.wav{suffix}")),
        )
        .unwrap();
    }
    let fresh = AssetRegistry::import_dir(assets.path()).unwrap();
    assert_eq!(fresh.path_of(&original.id), Some("audio/impact.wav"));
    assert_eq!(fresh.id_for_path("sound.wav"), None);
}

#[test]
fn move_does_not_clobber_an_existing_destination_or_sidecar() {
    let assets = AssetsDir::new();
    assets.write("sound.wav", WAV);
    let mut registry = AssetRegistry::import_dir(assets.path()).unwrap();
    let id = registry.id_for_path("sound.wav").unwrap().clone();
    assets.write("occupied.wav", WAV);
    assets.write("reserved.wav.meta.ron", b"untouched");
    for path in ["occupied.wav", "reserved.wav"] {
        assert!(matches!(
            registry.move_asset(assets.path(), "sound.wav", path),
            Err(AssetError::DestinationExists(_))
        ));
    }
    assert_eq!(assets.sidecar("sound.wav").id, id);
    assert!(assets.path().join("sound.wav").is_file());
    assert_eq!(registry.path_of(&id), Some("sound.wav"));
}

#[test]
fn detects_duplicate_ids_in_sorted_path_order() {
    let assets = AssetsDir::new();
    assets.write("z.png", PNG);
    let original = AssetRegistry::import_file(assets.path(), "z.png").unwrap();
    assets.write("a/copy.png", PNG);
    fs::copy(
        assets.path().join("z.png.meta.ron"),
        assets.path().join("a/copy.png.meta.ron"),
    )
    .unwrap();
    assert!(matches!(
        AssetRegistry::import_dir(assets.path()),
        Err(AssetError::DuplicateId { id, first, second })
            if id == original.id && first == "a/copy.png" && second == "z.png"
    ));
}

#[test]
fn ignores_sidecars_and_unsupported_extensions_when_scanning() {
    let assets = AssetsDir::new();
    assets.write("unknown.txt", PNG);
    assets.write("orphan.png.meta.ron", b"unused");
    let registry = AssetRegistry::import_dir(assets.path()).unwrap();
    assert!(registry.is_empty());
    assert_eq!(registry.records().count(), 0);
    assert_eq!(registry.id_for_path("unknown.txt"), None);
    assert!(matches!(
        AssetRegistry::import_file(assets.path(), "unknown.txt"),
        Err(AssetError::UnsupportedFormat(_))
    ));
}

#[test]
#[cfg(unix)]
fn read_only_index_skips_invalid_paths_without_sidecars() {
    use std::os::unix::ffi::OsStrExt;

    let assets = AssetsDir::new();
    assets.write("sprite.png", PNG);
    let record = AssetRegistry::import_file(assets.path(), "sprite.png").unwrap();
    assets.write("draft:idle.png", PNG);
    let draft = std::ffi::OsStr::from_bytes(b"draft-\xff.png");
    fs::write(assets.path().join(draft), PNG).unwrap();

    let registry = AssetRegistry::load_imported_dir(assets.path()).unwrap();
    assert_eq!(registry.len(), 1);
    assert_eq!(registry.get(&record.id), Some(&record));
    assert!(!assets.path().join("draft:idle.png.meta.ron").exists());

    let sidecar = assets.sidecar("sprite.png").to_ron().unwrap();
    assets.write("draft:idle.png.meta.ron", sidecar.as_bytes());
    assert!(matches!(
        AssetRegistry::load_imported_dir(assets.path()),
        Err(AssetError::InvalidPath(path)) if path == Path::new("draft:idle.png")
    ));
}

#[test]
fn rejects_absolute_and_non_normalized_paths() {
    let assets = AssetsDir::new();
    assets.write("sprite.png", PNG);
    let mut registry = AssetRegistry::import_dir(assets.path()).unwrap();
    let absolute = assets.path().join("sprite.png");
    for path in [
        "",
        "../outside.png",
        "textures/../sprite.png",
        absolute.to_str().unwrap(),
        "C:/external/sprite.png",
        "./sprite.png",
        "textures//sprite.png",
    ] {
        assert!(matches!(
            AssetRegistry::import_file(assets.path(), path),
            Err(AssetError::InvalidPath(_))
        ));
        assert!(matches!(
            registry.move_asset(assets.path(), "sprite.png", path),
            Err(AssetError::InvalidPath(_))
        ));
    }
}

#[cfg(unix)]
#[test]
fn skips_symlinks_during_scan_and_rejects_explicit_symlink_paths() {
    use std::os::unix::fs::symlink;

    let assets = AssetsDir::new();
    let external = AssetsDir::new();
    external.write("sprite.png", PNG);
    symlink(external.path(), assets.path().join("outside")).unwrap();
    symlink(
        external.path().join("sprite.png"),
        assets.path().join("linked.png"),
    )
    .unwrap();
    assert!(AssetRegistry::import_dir(assets.path()).unwrap().is_empty());
    for path in ["outside/sprite.png", "linked.png"] {
        assert!(matches!(
            AssetRegistry::import_file(assets.path(), path),
            Err(AssetError::InvalidPath(_))
        ));
    }
    assert!(!external.path().join("sprite.png.meta.ron").exists());
}

#[test]
fn rejects_unsupported_sidecar_versions_without_overwriting_them() {
    let assets = AssetsDir::new();
    assets.write("sprite.png", PNG);
    AssetRegistry::import_file(assets.path(), "sprite.png").unwrap();
    let sidecar_path = assets.path().join("sprite.png.meta.ron");
    let original = fs::read_to_string(&sidecar_path).unwrap();
    let future = original.replacen("schema_version: 1", "schema_version: 2", 1);
    fs::write(&sidecar_path, &future).unwrap();

    assert!(matches!(
        AssetRegistry::import_dir(assets.path()),
        Err(AssetError::UnsupportedSchemaVersion(2))
    ));
    assert_eq!(fs::read_to_string(&sidecar_path).unwrap(), future);
}
