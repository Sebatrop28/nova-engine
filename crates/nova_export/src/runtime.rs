use crate::{write_file, ExportError};
use std::path::Path;

pub(crate) const MAIN_SOURCE: &str = include_str!("../../nova_runtime/src/main.rs");
pub(crate) const MANIFEST: &str = include_str!("../../nova_runtime/Cargo.toml");

pub(crate) fn snapshot(output: &Path) -> Result<(), ExportError> {
    macro_rules! snapshot {
        ($($relative:literal),+ $(,)?) => {
            $(write_file(output, $relative, include_str!(concat!("../../../", $relative)))?;)+
        };
    }
    snapshot!(
        "Cargo.lock",
        "rust-toolchain.toml",
        "assets/scenes/sample.ron",
        "crates/nova_assets/Cargo.toml",
        "crates/nova_assets/src/error.rs",
        "crates/nova_assets/src/format.rs",
        "crates/nova_assets/src/lib.rs",
        "crates/nova_assets/src/registry.rs",
        "crates/nova_core/Cargo.toml",
        "crates/nova_core/src/combat.rs",
        "crates/nova_core/src/input.rs",
        "crates/nova_core/src/lib.rs",
        "crates/nova_core/src/scene.rs",
        "crates/nova_scripting/Cargo.toml",
        "crates/nova_scripting/src/lib.rs",
        "crates/nova_scripting/src/visual.rs",
        "crates/nova_scripting/src/visual/compiler.rs",
        "crates/nova_runtime/src/animation.rs",
        "crates/nova_runtime/src/audio.rs",
        "crates/nova_runtime/src/input.rs",
        "crates/nova_runtime/src/physics.rs",
        "crates/nova_runtime/src/scripting.rs",
    );
    Ok(())
}
