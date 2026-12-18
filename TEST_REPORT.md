# NOVA test report

Local workspace verification on 2026-12-18: Ubuntu 22.04.5 LTS, x86-64,
Rust 1.100.0. Hosted CI runs on Linux and Windows; consult the pull request
checks for the result on each platform.

| Local check | Observed result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo build --workspace --locked` | Exit 0; built editor, runtime, and libraries. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo test --workspace --locked` | 84 passed, 0 failed: 18 assets, 21 core, 12 editor, 18 runtime, 15 scripting. Coverage includes sprite AssetId round-trip and resolution after moving the imported PNG and sidecar, read-only indexing, v1 scene and project migration with legacy texture paths preserved, editor docking/console/undo tests, sprite animation layouts/playback, optional `Script` component round-trip and path validation, and runtime `on_start`/`on_update(dt)` execution, unwrapped rotation, scripted collider sync, non-regular file rejection, and non-panicking error reporting. Two Unix-only tests cover ignored unimported paths and headless loading from a non-UTF-8 directory. See the animation, scripting, editor, and physics sections below for their coverage. |
| `env -u DISPLAY -u WAYLAND_DISPLAY target/debug/nova_runtime --headless` | Exit 0 after loading the built-in v1 sample and updating without a display. |
| `env -u DISPLAY -u WAYLAND_DISPLAY target/debug/nova_runtime --headless --assets assets assets/scenes/textured.ron` | Exit 0 after resolving the scene's imported PNG ID and updating without a display. |
| `env -u DISPLAY -u WAYLAND_DISPLAY target/debug/nova_runtime --headless assets/scenes/scripted.ron` | Exit 0 after loading `assets/scenes/scripted.ron`, running `scripted.rhai` `on_start` and `on_update`, and updating without a display. |
| `nova_runtime --headless missing-scene.ron` | Exit 1 with the scene path and an I/O error. |
| `cargo tree -p nova_runtime --locked` | No editor, `bevy_egui`, or `egui` dependencies. |

## Sprite animation coverage

- `nova_core`: RON round-trips grid and explicit-rectangle layouts and
  named clip data; malformed clips are rejected; the checked-in v1 and v2
  scenes still load without an animation component.
- `nova_runtime`: tests cover clip order, fractional frame progress,
  looping, one-shot clamping, and clip selection/reset. A headless Bevy test
  loads `assets/scenes/animated.ron` and checks both sprites' source
  rectangles at the same fixed ticks under two update cadences.
- `target/debug/nova_runtime --headless assets/scenes/animated.ron`
  exited 0 with display variables unset. Graphical playback was not verified
  by this check.

## Rhai scripting coverage

On Linux, `cargo test -p nova_scripting --locked` passed five unit tests and
ten integration tests. The suite exercises real `.rhai` file loading and named source,
optional start and update hooks, global constants, persistent per-entity scope, position,
rotation and scale changes, and ordered, bounded logs. It also covers
script diagnostics and resource limits for initialization and hooks,
including operation-budget exhaustion and blocked imports, filesystem calls,
and blocking sleeps. It also checks that oversized persistent arrays and
string data cannot survive indexed writes or a failed array push.

In `nova_core` and `nova_runtime`, six additional tests cover `Script`
component RON round-trips, v1/v2 backward compatibility without `script`,
relative `.rhai` path validation, `on_start`/`on_update(dt)` 2D transform
mutations (position, rotation, scale), clean non-panicking error reporting
across load/syntax/start/update failures without interrupting healthy
entities, and headless execution of `assets/scenes/scripted.ron` +
`assets/scenes/scripted.rhai`.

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

Launched `target/debug/nova_runtime --assets assets assets/scenes/textured.ron`
on X11 with Mesa llvmpipe (CPU, Vulkan). The runtime drew the imported PNG
sprite with its satellite illustration, lettering, and transparent corners
visible over the scene background.

![Imported PNG sprite rendered by NOVA Runtime](docs/evidence/linux-runtime-textured.png)

## Manual Linux editor smoke check (bootstrap)

Launched the editor on X11 using Mesa llvmpipe through Vulkan. Visually
verified the window title, menu bar, hierarchy, inspector, console, and
viewport; File → Quit closed the window and exited with code 0.

![NOVA Editor running on Linux](docs/evidence/linux-editor.png)

Desktop launches and textured sprite rendering outside Linux were not covered
by this bootstrap check.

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

## Scene authoring

Local verification on Ubuntu 22.04.5 with Rust 1.100.0:

| Check | Observed result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo build --workspace --locked` | Exit 0. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo test --workspace --locked` | 74 passed, 0 failed. |
| `xvfb-run -a --server-args="-screen 0 1600x900x24" python3 .github/smoke_test.py` | Headless runtime exited cleanly without a display; editor opened under Xvfb and exited cleanly on close. |
| `cargo tree -p nova_runtime --locked` | No editor, `bevy_egui`, or `egui` dependencies. |

Editor tests cover creation, rename, cycle rejection and reparenting,
subtree deletion/restoration with stable IDs, component editing and invalid
collider rejection, undo/redo, RON save and reopen, and snapshotting unsaved
edits without overwriting the source scene. Viewport tests cover inherited
transforms and polygon picking.

On Linux/X11, clicked the relay chassis in the sample viewport and verified
its outline, highlighted Hierarchy row and populated Inspector. Play opened a
separate Orbital Relay runtime window and the editor reported its clean exit.
The session screenshot is `/home/ubuntu/screens/editor.png`.

## 2D physics

Rechecked on Ubuntu 22.04.5 with Rust 1.100.0. The PR workflow runs the
workspace checks on both Linux and Windows; graphical testing was Linux/X11
only.

| Local check | Observed result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo build --workspace --locked` | Exit 0. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo test --workspace --locked` | 44 passed, 0 failed. Physics tests cover v2 round-trip with a sprite AssetId, v1 scene and project migration preserving physics and legacy sprite paths, v1 scenes without physics, invalid dimensions and velocity, box/circle contacts, shared dynamic impulses, and deterministic landing after 240 ticks at two frame cadences. |
| `env -u DISPLAY -u WAYLAND_DISPLAY target/debug/nova_runtime --headless assets/scenes/physics.ron` | Exit 0; loaded and instantiated the physics sample without a display. |
| `cargo tree -p nova_runtime --locked` | No editor, `bevy_egui`, or `egui` dependencies. |

Ran `target/debug/nova_runtime assets/scenes/physics.ron` on X11 with
Mesa llvmpipe (Vulkan). Captured the bodies in mid-fall and after settling:
the outer blocks landed on separate platforms, and the center blocks
stacked on the floor. The window closed with exit 0.
