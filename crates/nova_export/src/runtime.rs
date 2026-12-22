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
        "crates/nova_core/src/database.rs",
        "crates/nova_core/src/input.rs",
        "crates/nova_core/src/level3d.rs",
        "crates/nova_core/src/lib.rs",
        "crates/nova_core/src/mechanics.rs",
        "crates/nova_core/src/model3d.rs",
        "crates/nova_core/src/scene.rs",
        "crates/nova_core/src/tilemap.rs",
        "crates/nova_core/src/world.rs",
        "crates/nova_scripting/Cargo.toml",
        "crates/nova_scripting/src/lib.rs",
        "crates/nova_scripting/src/mechanics.rs",
        "crates/nova_scripting/src/rpg.rs",
        "crates/nova_scripting/src/visual.rs",
        "crates/nova_scripting/src/visual/compiler.rs",
        "crates/nova_runtime/build.rs",
        "crates/nova_runtime/src/animation.rs",
        "crates/nova_runtime/src/audio.rs",
        "crates/nova_runtime/src/camera.rs",
        "crates/nova_runtime/src/input.rs",
        "crates/nova_runtime/src/level3d.rs",
        "crates/nova_runtime/src/lib.rs",
        "crates/nova_runtime/src/mechanics.rs",
        "crates/nova_runtime/src/model3d.rs",
        "crates/nova_runtime/src/physics.rs",
        "crates/nova_runtime/src/rpg.rs",
        "crates/nova_runtime/src/rpg/battle.rs",
        "crates/nova_runtime/src/rpg/dialogue.rs",
        "crates/nova_runtime/src/rpg/transfer.rs",
        "crates/nova_runtime/src/rpg_runtime.rs",
        "crates/nova_runtime/src/scripting.rs",
        "crates/nova_runtime/src/tiles.rs",
    );
    Ok(())
}
