use crate::{
    at, bundle_path, encode_manifest, write_bundle, ExportError, ValidatedProject, ASSETS,
    EXPORT_MANIFEST, VERSION,
};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

mod runtime;

const MIN_ANDROID_SDK: u32 = 21;
const MAX_VERSION_CODE: u32 = 2_100_000_000;

/// Android settings supplied separately from the platform-independent project manifest.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AndroidExportConfig {
    pub application_id: String,
    pub app_name: String,
    pub version_code: u32,
    pub version_name: String,
    pub min_sdk: u32,
    pub target_sdk: u32,
}

impl AndroidExportConfig {
    pub fn load(path: &Path) -> Result<Self, ExportError> {
        at(path, ron::from_str(&at(path, fs::read_to_string(path))?))
    }

    pub fn validate(&self) -> Result<(), ExportError> {
        let mut segments = self.application_id.split('.');
        if segments.clone().count() < 2
            || !segments.all(|segment| {
                let mut bytes = segment.bytes();
                bytes.next().is_some_and(|byte| byte.is_ascii_alphabetic())
                    && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            })
        {
            return Err(ExportError(
                "Android application_id must contain at least two dot-separated ASCII identifiers, each starting with a letter".into(),
            ));
        }
        for (field, value) in [
            ("app_name", &self.app_name),
            ("version_name", &self.version_name),
        ] {
            if value.trim().is_empty()
                || value
                    .chars()
                    .any(|ch| ch.is_control() || matches!(ch, '\u{fffe}' | '\u{ffff}'))
            {
                return Err(ExportError(format!(
                    "Android {field} must be non-blank and contain no control or invalid XML characters"
                )));
            }
        }
        if !(1..=MAX_VERSION_CODE).contains(&self.version_code) {
            return Err(ExportError(format!(
                "Android version_code must be between 1 and {MAX_VERSION_CODE}"
            )));
        }
        if self.min_sdk < MIN_ANDROID_SDK
            || self.target_sdk < self.min_sdk
            || self.target_sdk > i32::MAX as u32
        {
            return Err(ExportError(format!(
                "Android SDK levels must satisfy {MIN_ANDROID_SDK} <= min_sdk <= target_sdk <= {}",
                i32::MAX
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AndroidExportManifest {
    pub version: u32,
    pub name: String,
    pub platform: String,
    pub entry_scene: String,
    pub assets_dir: String,
    pub android: AndroidExportConfig,
}

/// Generates an Android project without invoking the Android toolchain.
/// The output directory must not already exist.
pub fn export_android(
    project_manifest: &Path,
    config: &AndroidExportConfig,
    output: &Path,
) -> Result<AndroidExportManifest, ExportError> {
    config.validate()?;
    let project = ValidatedProject::load(project_manifest, true)?;
    let packaged_files = runtime::packaged_files(&project.files)?;
    let output = bundle_path(output, &project.root)?;
    let manifest = AndroidExportManifest {
        version: VERSION,
        name: project.manifest.name,
        platform: "android".into(),
        entry_scene: project.manifest.entry_scene,
        assets_dir: ASSETS.into(),
        android: config.clone(),
    };
    let encoded = encode_manifest(&manifest)?;
    write_bundle(&output, || {
        let assets = output.join("src/main/assets");
        at(&assets, fs::create_dir_all(&assets))?;
        project.files.copy_to(&project.root, &assets)?;
        let path = assets.join(EXPORT_MANIFEST);
        at(&path, fs::write(&path, encoded))?;
        write_android_project(&output, &manifest)?;
        runtime::write(&output, &manifest, &packaged_files)
    })?;
    Ok(manifest)
}

fn write_android_project(
    output: &Path,
    manifest: &AndroidExportManifest,
) -> Result<(), ExportError> {
    let config = &manifest.android;
    let version_name = config
        .version_name
        .replace('\\', "\\\\")
        .replace('\'', "\\'");
    let build = format!(
        include_str!("../templates/android/build.gradle"),
        application_id = config.application_id,
        version_name = version_name,
        version_code = config.version_code,
        min_sdk = config.min_sdk,
        target_sdk = config.target_sdk,
        compile_sdk = config.target_sdk.max(35),
    );
    let readme = format!(
        include_str!("../templates/android/README.md"),
        compile_sdk = config.target_sdk.max(35),
    );
    for (relative, contents) in [
        (
            "settings.gradle",
            include_str!("../templates/android/settings.gradle"),
        ),
        ("build.gradle", &build),
        (
            "src/main/AndroidManifest.xml",
            include_str!("../templates/android/AndroidManifest.xml"),
        ),
        (
            "src/main/res/values/strings.xml",
            &strings_xml(&config.app_name),
        ),
        ("README.md", &readme),
    ] {
        write_file(output, relative, contents)?;
    }
    Ok(())
}

fn strings_xml(label: &str) -> String {
    let escaped = label
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\\', "\\\\")
        .replace('"', "\\&quot;");
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources>\n    <string name=\"app_name\">\"{escaped}\"</string>\n</resources>\n")
}

fn write_file(output: &Path, relative: &str, contents: &str) -> Result<(), ExportError> {
    let path = output.join(relative);
    let parent = path.parent().expect("file has a parent");
    at(parent, fs::create_dir_all(parent))?;
    at(&path, fs::write(&path, contents))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> AndroidExportConfig {
        ron::from_str(include_str!("../tests/fixtures/android.ron")).unwrap()
    }

    #[test]
    fn checks_android_application_id_segments() {
        let mut config = config();
        assert!(config.validate().is_ok());
        for package in [
            "relay",
            ".relay",
            "io.",
            "io..relay",
            "1io.relay",
            "io._relay",
            "io.re-lay",
            "io.rel ay",
            "io.rélay",
        ] {
            config.application_id = package.into();
            assert!(config
                .validate()
                .unwrap_err()
                .to_string()
                .contains("application_id"));
        }
    }

    #[test]
    fn checks_android_names_versions_and_sdk_range() {
        let config = config();
        for (invalid, field) in [
            (
                AndroidExportConfig {
                    app_name: " ".into(),
                    ..config.clone()
                },
                "app_name",
            ),
            (
                AndroidExportConfig {
                    app_name: "\u{ffff}".into(),
                    ..config.clone()
                },
                "app_name",
            ),
            (
                AndroidExportConfig {
                    version_name: "".into(),
                    ..config.clone()
                },
                "version_name",
            ),
            (
                AndroidExportConfig {
                    version_name: "v\n2".into(),
                    ..config.clone()
                },
                "version_name",
            ),
            (
                AndroidExportConfig {
                    version_code: 0,
                    ..config.clone()
                },
                "version_code",
            ),
            (
                AndroidExportConfig {
                    version_code: MAX_VERSION_CODE + 1,
                    ..config.clone()
                },
                "version_code",
            ),
            (
                AndroidExportConfig {
                    min_sdk: 20,
                    ..config.clone()
                },
                "min_sdk",
            ),
            (
                AndroidExportConfig {
                    target_sdk: 22,
                    ..config.clone()
                },
                "target_sdk",
            ),
            (
                AndroidExportConfig {
                    target_sdk: u32::MAX,
                    ..config.clone()
                },
                "target_sdk",
            ),
        ] {
            assert!(
                invalid.validate().unwrap_err().to_string().contains(field),
                "{invalid:?}"
            );
        }
        assert!(AndroidExportConfig {
            min_sdk: MIN_ANDROID_SDK,
            target_sdk: MIN_ANDROID_SDK,
            version_code: MAX_VERSION_CODE,
            ..config
        }
        .validate()
        .is_ok());
    }
}
