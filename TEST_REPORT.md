# NOVA test report

Local workspace verification on 2026-12-18: Ubuntu 22.04.5 LTS, x86-64,
Rust 1.100.0. The hosted Linux workflow runs on pull requests; consult the
pull request checks for its result.

| Local check | Observed result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo build --workspace --locked` | Exit 0; built editor, runtime, and libraries. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo test --workspace --locked` | 22 passed, 0 failed, including 17 `nova_assets` tests for PNG/audio headers, sidecar validation and atomic-write cleanup, stable IDs across re-import and moves, duplicate IDs, and path rejection. |
| `env -u DISPLAY -u WAYLAND_DISPLAY cargo run --locked -p nova_runtime -- --headless` | Exit 0 without a display. |
| `cargo tree -p nova_runtime --locked` | No editor, `bevy_egui`, or `egui` dependencies. |

## Linux editor smoke check

Launched the editor on X11 using Mesa llvmpipe through Vulkan. Visually
verified the window title, menu bar, hierarchy, inspector, console, and
viewport; File → Quit closed the window and exited with code 0.

![NOVA Editor running on Linux](docs/evidence/linux-editor.png)

The runtime desktop window and other operating systems were not smoke
tested. The editor does not yet implement asset import, scene editing,
gameplay, or exports.

## Docking, Console, and command history

Local verification on 2026-12-18: Ubuntu 22.04.5 LTS, x86-64,
Rust 1.100.0.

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
