# NOVA test report

Local workspace verification on 2026-12-18: Ubuntu 22.04.5 LTS, x86-64,
Rust 1.100.0. The hosted Linux workflow runs on pull requests; consult the
pull request checks for its result.

| Local check | Observed result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo build --workspace --locked` | Exit 0; built editor, runtime, and libraries. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo test --workspace --locked` | 35 passed, 0 failed: 17 assets, 11 core, 5 runtime, 2 scripting. New coverage includes sprite AssetId round-trip and resolution after moving the imported PNG and sidecar, read-only indexing, and v1 scene and project migration with legacy texture paths preserved. |
| `env -u DISPLAY -u WAYLAND_DISPLAY target/debug/nova_runtime --headless` | Exit 0 after loading the built-in v1 sample and updating without a display. |
| `env -u DISPLAY -u WAYLAND_DISPLAY target/debug/nova_runtime --headless --assets assets assets/scenes/textured.ron` | Exit 0 after resolving the scene's imported PNG ID and updating without a display. |
| `nova_runtime --headless missing-scene.ron` | Exit 1 with the scene path and an I/O error. |
| `cargo tree -p nova_runtime --locked` | No editor, `bevy_egui`, or `egui` dependencies. |

## Linux runtime smoke check

Launched `target/debug/nova_runtime assets/scenes/sample.ron` on X11
using Mesa llvmpipe through Vulkan. Visually verified that the satellite's
two solar panels and antenna were rendered as a single tilted assembly
while independent stars remained at their authored positions. The window
closed with exit 0.

![Orbital Relay sample rendered by NOVA Runtime](docs/evidence/linux-runtime.png)

Launched `target/debug/nova_runtime --assets assets assets/scenes/textured.ron`
on X11 with Mesa llvmpipe (CPU, Vulkan). The runtime drew the imported PNG
sprite with its satellite illustration, lettering, and transparent corners
visible over the scene background.

![Imported PNG sprite rendered by NOVA Runtime](docs/evidence/linux-runtime-textured.png)

## Linux editor smoke check (bootstrap)

Launched the editor on X11 using Mesa llvmpipe through Vulkan. Visually
verified the window title, menu bar, hierarchy, inspector, console, and
viewport; File → Quit closed the window and exited with code 0.

![NOVA Editor running on Linux](docs/evidence/linux-editor.png)

Other operating systems were not smoke tested for this change. The editor
does not yet implement asset import, scene editing, gameplay, or exports.
