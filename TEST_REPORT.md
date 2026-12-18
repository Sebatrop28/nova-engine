# NOVA test report

Local workspace verification on 2026-12-18: Ubuntu 22.04.5 LTS, x86-64,
Rust 1.100.0. Hosted CI runs on Linux and Windows; consult the pull request
checks for the result on each platform.

| Local check | Observed result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo build --workspace --locked` | Exit 0; built editor, runtime, and libraries. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo test --workspace --locked` | 33 passed, 0 failed: 17 assets, 10 core, 4 runtime, 2 scripting. Asset tests cover PNG/audio headers, sidecar validation and atomic-write cleanup, stable IDs across re-import and moves, duplicate IDs, and path rejection. Scene and runtime tests cover round-trip and ID persistence, named RON loading, hierarchy and camera validation, version rejection, legacy project migration, sprite path rejection, and scene-to-ECS transforms. |
| `env -u DISPLAY -u WAYLAND_DISPLAY cargo run --locked -p nova_runtime -- --headless` | Exit 0 after loading the built-in sample and updating without a display. |
| `nova_runtime --headless missing-scene.ron` | Exit 1 with the scene path and an I/O error. |
| `cargo tree -p nova_runtime --locked` | No editor, `bevy_egui`, or `egui` dependencies. |

## Automated smoke checks

- **Linux and Windows:** Launch the built runtime with `--headless` and
  display environment variables removed. Require a clean exit after the
  runtime loads the built-in sample scene and updates once.
- **Linux:** Launch the built editor under Xvfb and Openbox, wait for its
  window to appear, send a window close request, and require a clean exit.
  This checks the application lifecycle, not the visual layout or File menu.

To reproduce from the workspace root on Linux with the CI dependencies
installed:

```sh
cargo build --workspace --locked
xvfb-run -a --server-args="-screen 0 1600x900x24" python3 .github/smoke_test.py
```

On Windows, after the workspace build, run `python .github/smoke_test.py`
for the runtime-only check.

Both Linux smoke launches exited with code 0 locally; the editor used Mesa
llvmpipe.

## Manual Linux runtime smoke check

Launched `target/debug/nova_runtime assets/scenes/sample.ron` on X11
using Mesa llvmpipe through Vulkan. Visually verified that the satellite's
two solar panels and antenna were rendered as a single tilted assembly
while independent stars remained at their authored positions. The window
closed with exit 0.

![Orbital Relay sample rendered by NOVA Runtime](docs/evidence/linux-runtime.png)

## Manual Linux editor smoke check (bootstrap)

Launched the editor on X11 using Mesa llvmpipe through Vulkan. Visually
verified the window title, menu bar, hierarchy, inspector, console, and
viewport; File → Quit closed the window and exited with code 0.

![NOVA Editor running on Linux](docs/evidence/linux-editor.png)

Desktop launches outside Linux and textured sprite rendering are not covered.
The editor does not yet implement asset import, scene editing, gameplay, or
exports.

## Docking, Console, and command history

Initial editor verification before integrating the scene and asset changes,
on 2026-12-18: Ubuntu 22.04.5 LTS, x86-64, Rust 1.100.0.

| Local check | Observed result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo build --workspace --locked` | Exit 0. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo test --workspace --locked` | 14 passed, 0 failed. New coverage: command order, branching, limits and empty history; all three keyboard shortcuts; log capture, filters, eviction and clearing; dock layout round-trip and invalid input. |
| `env -u DISPLAY -u WAYLAND_DISPLAY target/debug/nova_runtime --headless` | Exit 0 without a display. |
| `cargo tree -p nova_runtime --locked` | No editor, `bevy_egui`, or `egui` dependencies. |

On Linux/X11 with Mesa llvmpipe, verified the four default dock panels, actual
engine logs, the Warnings and errors filter, and Clear. Resized the Hierarchy
and redocked Inspector beside Scene Viewport, closed the window, then relaunched
to verify that both changes were restored. View → Reset Layout restored
the default arrangement. The Edit menu showed Undo and Redo disabled with
empty history; key dispatch with populated history was verified in tests.
Screenshots were captured for the default, filtered, and restored layouts.
