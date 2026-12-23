# NOVA Engine

NOVA is a game engine and visual editor for 2D games and customizable 3D levels, built in Rust with Bevy, egui, RON, and Rhai. The visual editor (`nova_editor`) and the standalone game runtime (`nova_runtime`) are separate crates so exported games ship without editor or UI dependencies.

**[Guía completa de NOVA en español](docs/GUIA_COMPLETA.md)** — manual ilustrado del editor, con ejercicios y pasos de exportación.

## Features in v0.4.0-alpha

- **Visual Editor (`nova_editor`)**: Dockable tabs with saved layout, 128-step undo/redo, and RON scene open/save. **File > Project Manager** creates, opens, and switches projects. Use native file and folder pickers on Windows and Linux or paste paths with Ctrl+V. **View > Language** switches the localized editor UI between seven languages and remembers your choice: English, Spanish, Portuguese, French, German, Simplified Chinese, and Japanese. CJK fonts are bundled.
- **Studio tools**: Use **Character Studio** to create reusable characters with scripts, **Stage / Scenario** to add backgrounds and spawn points, and **Environment & Workspace** to customize scene lighting and the editor workspace independently. **Animation Studio** imports PNG/GIF animations and lets you trigger animations at selected moments or on actions.
- **Scenes & Assets (`nova_core`, `nova_assets`)**: Versioned v2 RON scenes with parent-child hierarchies, 2D transforms, sprites, cameras, 2D rigid bodies/colliders, sprite animations, audio sources, and `.meta.ron` asset sidecars with stable IDs.
- **Standalone Runtime (`nova_runtime`)**: Play from the editor or run a project directly. The runtime reads `project.ron` from the current directory or from `--project DIR`, using the entry scene, asset root, and inline keyboard bindings unless overridden on the command line.
- **Scripting & Input (`nova_scripting`, `nova_runtime`)**: Rhai and Visual Script run in a bounded in-process host with lifecycle and contact hooks, transform and logging APIs, and remappable keyboard actions (`--input-map`). Both can control sprite animations and audio on the scripted entity. Use **Mechanics** to define reusable Rhai behavior for characters, NPCs, and the world, with typed parameters that can be overridden on attachment.
- **Export (`nova_export`)**: Validated, editor-free Linux and Windows bundles with launchers and automatic headless verification, plus Android Gradle project and WebAssembly bundle generation. Desktop, Android, and WebAssembly exports package a project's custom `asset_root` under `assets/` and preserve its `input_map`.
- **RPG tools**: Paint ground, decoration, collision, and overhead layers on scrolling tilemaps up to 512 × 512 tiles with an Undertale-style follow camera. Edit RPG data in `database.ron` and add RPG commands from the Visual Script palette in any editor language. The native runtime handles tile collision and RPG events for dialogue, choices, switches, variables, inventory, healing, map transfers, battles, and save slots.
- **3D Levels**: Customize terrain, lighting, camera, and props. Import GLB, glTF, or OBJ models, reuse templates from the 3D character library, and assign one of seven built-in 3D animation presets or import custom GLB/glTF clips.
- **Display Preview**: Preview 2D and 3D scenes in desktop, phone, and tablet frames in landscape or portrait, with optional safe-area guides. Save a display preset for Play and exports.

See the [v0.3.0-alpha RPG integration test report](TEST_REPORT.md#v030-alpha-rpg-integration)
for historical verification coverage. That milestone run did not verify Android APK
assembly or device/emulator startup, browser execution of the current
WebAssembly bundle, audible playback, real-display or hardware GPU
rendering, or the editor and its translations by manual visual review.

## Quick Start

### Download a release

**v0.4.0-alpha is an alpha prerelease, not a stable release.** For other
versions and release notes, see [GitHub Releases](https://github.com/Sebatrop28/nova-engine/releases).

| Platform | Standalone download | Checksum |
| --- | --- | --- |
| Windows x86-64 | [ZIP](https://github.com/Sebatrop28/nova-engine/releases/download/v0.4.0-alpha/nova-v0.4.0-alpha-windows-x86_64.zip) | [SHA-256](https://github.com/Sebatrop28/nova-engine/releases/download/v0.4.0-alpha/nova-v0.4.0-alpha-windows-x86_64.zip.sha256) |
| Linux x86-64 | [tar.gz](https://github.com/Sebatrop28/nova-engine/releases/download/v0.4.0-alpha/nova-v0.4.0-alpha-linux-x86_64.tar.gz) | [SHA-256](https://github.com/Sebatrop28/nova-engine/releases/download/v0.4.0-alpha/nova-v0.4.0-alpha-linux-x86_64.tar.gz.sha256) |

Extract the archive and launch `nova_editor.exe` (Windows) or `./nova_editor`
(Linux) from the extracted directory. Keep the bundled `nova_runtime` and
`nova_export` binaries beside the editor. Play and Export launch these
sibling binaries without Rust or Cargo. Building the generated Android or
WebAssembly projects still requires their respective toolchains.
The Linux build uses the system's X11, graphics, and ALSA runtime libraries.

### Build from source

Install [Rustup](https://rustup.rs/) (the repository pins Rust `1.100.0` in `rust-toolchain.toml`).

On Ubuntu/Debian, install the X11, graphics, and ALSA development libraries first:

```sh
sudo apt-get install libx11-dev libxi-dev libxcursor-dev libxrandr-dev \
  libxkbcommon-dev libxkbcommon-x11-0 libgl1-mesa-dri libvulkan1 \
  libasound2-dev pkg-config
```

Build the workspace (so `nova_runtime` is available to the editor's **Play** button) and launch the editor or runtime:

```sh
cargo build --workspace --locked
cargo run --locked -p nova_editor
```

Run the standalone runtime directly (append `--headless` to execute one update tick with no window or audio device):

```sh
cargo run --locked -p nova_runtime
cargo run --locked -p nova_runtime -- --assets assets assets/scenes/textured.ron
cargo run --locked -p nova_runtime -- assets/scenes/playable.ron
```

## Play Star Collector

[Star Collector](examples/star_collector/) is a complete mini-game with an
animated courier ship, three collectible stars, laser hazards, and an exit
beacon. Launch it from the repository root:

```sh
cargo run --locked -p nova_runtime -- --assets examples/star_collector/assets examples/star_collector/scenes/hangar.ron
```

Use **A/D** or **←/→** to steer and **Space** to boost to the elevated star.
Collect all three, then reach the green beacon before losing your three hull
points. Close and relaunch to retry. The same project exports to Desktop,
Android, and WebAssembly: see [Star Collector play and export instructions](docs/GETTING_STARTED.md#star-collector-demo).

## User Guides

Try [Lantern Trail](examples/lantern_trail/) for a two-level RPG with Spanish
dialogue, tilemaps, a native map transfer, and a headless replay.

- [Getting Started](docs/GETTING_STARTED.md) — prerequisites, building and running `nova_editor` and `nova_runtime`, and an editor panel walkthrough.
- [Scenes and Assets](docs/SCENES_AND_ASSETS.md) — v2 RON scene format, entity hierarchy, component reference, and the `nova_assets` sidecar workflow.
- [Scripting and Input](docs/SCRIPTING_AND_INPUT.md) — Rhai sandbox limits, script lifecycle, host API, default bindings, and `--input-map` customization.
- [Exporting Games](docs/EXPORTING.md) — packaging and verifying standalone Linux and Windows game bundles with `nova_export`.

## Project Documentation

See the [Roadmap](ROADMAP.md), [Architecture](ARCHITECTURE.md),
[Task Board](TASK_BOARD.md), [Test Report](TEST_REPORT.md), and
[Changelog](CHANGELOG.md).
