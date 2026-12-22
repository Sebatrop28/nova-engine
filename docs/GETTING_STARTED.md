# Getting Started with NOVA Engine

NOVA is a 2D game engine and visual editor built in Rust with Bevy, egui, RON, and Rhai. The visual editor (`nova_editor`) and the standalone game runtime (`nova_runtime`) are separate binaries in the same Cargo workspace.

## Prerequisites

- **Rust toolchain**: Install [Rustup](https://rustup.rs/). The repository pins Rust `1.100.0` (with `clippy` and `rustfmt`) in `rust-toolchain.toml`, which Rustup selects automatically.
- **Linux (Ubuntu/Debian)**: Install the X11, OpenGL/Vulkan, and ALSA development libraries needed by `nova_editor` and `nova_runtime`:

```sh
sudo apt-get update
sudo apt-get install -y \
  libasound2-dev pkg-config \
  libx11-dev libxi-dev libxcursor-dev libxrandr-dev \
  libxkbcommon-dev libxkbcommon-x11-0 libgl1-mesa-dri libvulkan1
```

  An X11 session with a working graphics driver is required for windowed mode. For headless smoke checks on servers without a display, `nova_runtime --headless` runs without X11 or an audio device.

- **Windows**: Install Rustup with the MSVC toolchain (Visual Studio Build Tools with the C++ workload). No extra system packages are required.

## Building the Workspace

Build the entire workspace first so `nova_runtime` is available alongside `nova_editor` when you click **Play** inside the editor:

```sh
cargo build --workspace --locked
```

## Running the Editor

Launch the visual editor from the repository root:

```sh
cargo run --locked -p nova_editor
```

On startup, `nova_editor` opens `assets/scenes/sample.ron` (*Orbital Relay*) if it exists in the current working directory, and falls back to the bundled copy of that scene otherwise.

## Running the Standalone Runtime

Run `nova_runtime` directly on any scene file:

```sh
cargo run --locked -p nova_runtime -- [--headless [--ticks N [--input-replay FILE]]] [--assets DIR] [--input-map FILE] [scene.ron]
```

| Flag / Argument | Description |
| --- | --- |
| `--headless` | Runs one update tick with `MinimalPlugins` (no window, GPU, or audio device). Useful for CI and export checks. |
| `--ticks N` | With `--headless`, enable logs and run N fixed simulation ticks after the initial update. For example, pass `--headless --ticks 4 assets/scenes/combat.ron` to observe the Combat Lab's collision and trigger scripts. |
| `--input-replay FILE` | With `--headless --ticks N`, read a RON map of zero-based frame numbers to held physical keys, e.g. `{0: [KeyD], 20: []}`. Each entry replaces the held set until the next entry. Keys still go through the runtime's normal input map. |
| `--assets DIR` | Directory containing imported assets and `.meta.ron` sidecars. Defaults to `assets` when no scene argument is passed, or to the scene's parent directory when a scene path is given. |
| `--input-map FILE` | Path to a RON `InputMap` file that replaces the default keyboard action bindings. See [Scripting and Input](SCRIPTING_AND_INPUT.md). |
| `[scene.ron]` | Path to a v1 or v2 RON scene file. Omit to run the bundled *Orbital Relay* sample. |

### Checked-in Sample Scenes

Run any of the repository's sample scenes from the repository root (append `--headless` to verify without opening a window):

| Sample scene | Command | Demonstrates |
| --- | --- | --- |
| `assets/scenes/sample.ron` | `cargo run --locked -p nova_runtime` | Parent-child entity hierarchy and solid-color 2D sprites (*Orbital Relay*). |
| `assets/scenes/textured.ron` | `cargo run --locked -p nova_runtime -- --assets assets assets/scenes/textured.ron` | Imported PNG sprite resolved by stable `asset_id`. |
| `assets/scenes/physics.ron` | `cargo run --locked -p nova_runtime -- assets/scenes/physics.ron` | Fixed-step 2D gravity, dynamic/static `RigidBody`, and `Box` colliders (*NOVA Physics Lab*). |
| `assets/scenes/animated.ron` | `cargo run --locked -p nova_runtime -- assets/scenes/animated.ron` | Looping (`Grid`) and one-shot (`Rects`) `SpriteAnimation` clips. |
| `assets/scenes/audio.ron` | `cargo run --locked -p nova_runtime -- --assets assets assets/scenes/audio.ron` | `AudioSource` playback of an imported WAV chime in windowed mode. |
| `assets/scenes/scripted.ron` | `cargo run --locked -p nova_runtime -- assets/scenes/scripted.ron` | Rhai `on_start` / `on_update(dt)` transform animation (`scripted.rhai`). |
| `assets/scenes/playable.ron` | `cargo run --locked -p nova_runtime -- assets/scenes/playable.ron` | Keyboard-controlled player movement (`WASD` / Arrow keys), `Space`, and `E` / `Enter` (`playable.rhai`). |

## Star Collector Demo

Start [Star Collector](../examples/star_collector/) from the repository root:

```sh
cargo run --locked -p nova_runtime -- --assets examples/star_collector/assets examples/star_collector/scenes/hangar.ron
```

Steer with **A/D** or **←/→**. Tap **Space** while on the floor to boost;
use it to reach the elevated star on the right. Your ship shrinks each
time a laser takes one of its three hull points. Move through lasers quickly:
a hit grants only half a second of invulnerability. Pick up all three stars
and touch the rotating green beacon. Your ship lands in **Cargo Secured** if
you make it or **Hull Lost** if it runs out of health. Relaunch to try again.

The project contains its own imported PNG sprite sheet and WAV soundtrack.
Rhai scripts move the player and collect stars; a visual graph moves the exit
trigger into the hangar and rotates its beacon. To watch a winning route in
the logs without a window or audio device:

```sh
cargo run --locked -p nova_runtime -- --headless --ticks 390 --input-replay examples/star_collector/replays/mission.ron --assets examples/star_collector/assets examples/star_collector/scenes/hangar.ron
```

### Export Star Collector

Run the following from the repository root. Use fresh output directories.
On Windows, use `target/debug/nova_runtime.exe` in the Desktop command:

```sh
cargo build --locked -p nova_runtime
cargo run --locked -p nova_export -- examples/star_collector/project.ron target/debug/nova_runtime target/star-desktop
cargo run --locked -p nova_export -- --target android examples/star_collector/project.ron examples/star_collector/android.ron target/star-android
cargo run --locked -p nova_export -- --target wasm examples/star_collector/project.ron target/star-web
```

- **Desktop:** Run `target/star-desktop/launch.sh` on Linux or
  `target\star-desktop\launch.cmd` on Windows. Append `--headless` for a smoke test.
- **Android:** Follow the generated README to build an APK with Gradle and
  the Android SDK/NDK. The demo uses keyboard controls and has no touch UI.
- **WebAssembly:** Follow the generated README to build with the Wasm
  toolchain, serve over HTTP, and open in a WebGL2 browser. Click the canvas
  before playing; autoplay may be blocked by browser policy.

The exporter generates the Android and web projects without building them.
See [Exporting Games](EXPORTING.md) for toolchain and deployment details.

## Editor Walkthrough

### Menu Bar and Layout

The top menu bar provides:

- **File**: `New`, `Open…`, `Save`, `Save As…`, and `Quit`. Opening a new scene, creating an untitled scene, or quitting with unsaved edits prompts to save, discard, or cancel. The title bar displays the active scene name with a `*` indicator when modified (hover for the full file path).
- **Edit**: `Undo` and `Redo`.
- **View**: `Reset Layout` restores the default four-panel docking arrangement.

Use **Browse…** next to a path to select it without typing. In **Project
Manager**, choose the destination folder for a new project or select
`project.ron` to open an existing project. In **Asset Browser**, **Import
Asset File…** selects and imports a PNG or supported audio file; **Import
Assets** still indexes files already in the asset directory. For a game
export, **Choose parent folder…** moves the new output directory into the
selected folder without changing its name. Paths can also be typed or
pasted. On Linux, the native picker uses the desktop portal or Zenity.

All four panels are dockable, resizable, and can be detached into floating windows. Your layout is saved automatically on exit to:

- **Linux**: `$XDG_CONFIG_HOME/nova-editor/layout.ron` (or `$HOME/.config/nova-editor/layout.ron`)
- **Windows**: `%APPDATA%\nova-editor\layout.ron`

### Hierarchy Panel

The **Hierarchy** panel manages the scene's entity tree:

- **+ Root**: Spawns a new root entity and selects it.
- **+ Child**: Spawns a new child under the currently selected entity.
- **Tree view**: Click an entity to select it; use `−` / `+` buttons to collapse or expand branches.
- **Parent dropdown**: Reparents the selected entity to `Root` or another entity (cycles are rejected).
- **Rename**: Opens an inline text box; click **Apply** or press `Enter` to commit, or **Cancel** to abort.
- **Delete**: Removes the selected entity and all of its descendants.

### Inspector Panel

The **Inspector** panel displays the selected entity's ID, `Name`, `Transform 2D` (`Position` X/Y, `Rotation` in radians, `Scale` X/Y), and toggleable optional components:

- **Sprite**: `Size` (X/Y), `Tint` (sRGB color picker), `Opacity` (`0.0`–`1.0`), `Asset ID` (for imported textures), and `Legacy path` (relative to the scene directory).
- **Camera2D**: `Zoom` (positive finite value).
- **RigidBody**: `Static` or `Dynamic` with initial `Velocity` (X/Y).
- **Collider**: `Box` (`Width`, `Height`) or `Circle` (`Radius`).

Edits stay in a local draft until you click **Apply** (which validates the scene and records a single undoable step) or **Revert** (which discards unsaved draft changes).

> **Note**: `Script`, `SpriteAnimation`, and `AudioSource` components are preserved intact when you edit and save a scene in `nova_editor`, and are currently authored directly in the scene `.ron` file. See [Scenes and Assets](SCENES_AND_ASSETS.md) and [Scripting and Input](SCRIPTING_AND_INPUT.md).

### Scene Viewport

The **Scene Viewport** renders a 2D preview of the active scene over a coordinate grid:

- **Click** a sprite, collider outline, or empty-entity crosshair to select it (cyan highlight).
- **Middle-drag** or **Right-drag** to pan.
- **Scroll** to zoom (`0.10x` to `16.0x`).
- **Reset View** centers the viewport back to the origin at `1.0x` zoom.

Textured sprites are resolved from the scene's asset root (for `asset_id`) or relative to the scene directory (for `asset_path`), and colliders are drawn as green outlines.

### Console Panel

The **Console** panel captures live Bevy and engine `tracing` logs into a 512-entry ring buffer:

- Filter entries by severity: `All levels`, `Debug and above`, `Info and above`, `Warnings and errors`, or `Errors only`.
- Click **Clear** to empty the current log buffer.

### Undo and Redo

Hierarchy actions (create, delete, reparent, rename) and committed Inspector edits are stored in a 128-step command stack.

- **Undo**: `Edit → Undo` or `Ctrl+Z`
- **Redo**: `Edit → Redo`, `Ctrl+Y`, or `Ctrl+Shift+Z`

Keyboard shortcuts are suppressed while typing in a text field or interacting with a modal file dialog.

### Play Mode

Click **▶ Play** in the Scene Viewport toolbar to launch the standalone `nova_runtime` executable beside `nova_editor`:

- Make sure `nova_runtime` has been built (`cargo build --workspace --locked` or `cargo build --locked -p nova_runtime`).
- If the scene is saved and unmodified on disk, **Play** runs the saved file directly.
- If the scene has unsaved changes (or was modified externally), **Play** writes a temporary `.nova-play-*.ron` snapshot and passes it to `nova_runtime` along with `--assets <asset_root>`. When a scene references relative scripts or legacy textures, the snapshot is written beside the scene file so relative paths continue to resolve.
- Click **Stop** (or close the runtime window) to end playback.

## Next Steps

- [Scenes and Assets](SCENES_AND_ASSETS.md) — v2 RON scene schema, all components, and the `nova_assets` sidecar workflow.
- [Scripting and Input](SCRIPTING_AND_INPUT.md) — Rhai scripting API, sandbox limits, and `--input-map` remapping.
- [Exporting Games](EXPORTING.md) — Packaging and verifying standalone Linux and Windows bundles with `nova_export`.
