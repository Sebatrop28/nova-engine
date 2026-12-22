# NOVA Engine

NOVA is a 2D game engine and visual editor built in Rust with Bevy, egui, RON, and Rhai. The visual editor (`nova_editor`) and the standalone game runtime (`nova_runtime`) are separate crates so exported games ship without editor or UI dependencies.

## Features in v0.3.0-alpha

- **Visual Editor (`nova_editor`)**: Dockable Hierarchy, Inspector, Scene Viewport, Asset Browser, Console, and Visual Script tabs with saved layout, 128-step undo/redo, and RON scene open/save. Use **File > Project Manager** to create or open a project, reopen recent projects, or switch with an unsaved-changes prompt. **View > Language** switches the editor UI between English (EN), Spanish (ES), Portuguese (PT), French (FR), and German (DE) and remembers your choice.
- **Scenes & Assets (`nova_core`, `nova_assets`)**: Versioned v2 RON scenes with parent-child hierarchies, 2D transforms, sprites, cameras, 2D rigid bodies/colliders, sprite animations, audio sources, and `.meta.ron` asset sidecars with stable IDs.
- **Standalone Runtime (`nova_runtime`)**: Play from the editor or run a project directly. The runtime reads `project.ron` from the current directory or from `--project DIR`, using the entry scene, asset root, and inline keyboard bindings unless overridden on the command line.
- **Scripting & Input (`nova_scripting`, `nova_runtime`)**: Rhai and Visual Script run in a bounded in-process host, with lifecycle and contact hooks, transform and logging APIs, and remappable keyboard actions (`--input-map`). Both can play and stop sprite animations and audio, and set audio volume on the scripted entity.
- **Export (`nova_export`)**: Validated, editor-free Linux and Windows bundles with launchers and automatic headless verification, plus Android Gradle project and WebAssembly bundle generation. All three export targets package a project's custom `asset_root` under `assets/` and preserve its `input_map`.
- **RPG tools**: Paint ground, decoration, collision, and overhead layers using the core tilemap model. Edit RPG data in `database.ron` and add RPG commands from the Visual Script palette in any editor language. The native runtime draws tilemaps, handles tile collision, and runs RPG events for dialogue, choices, switches, variables, inventory, healing, map transfers, battles, and save slots.

See the [test report](TEST_REPORT.md#v030-alpha-rpg-integration)
for verification coverage. The milestone run did not verify Android APK
assembly or device/emulator startup, browser execution of the current
WebAssembly bundle, audible playback, real-display or hardware GPU
rendering, or the editor and its translations by manual visual review.

## Quick Start

### Download a release

**v0.3.0-alpha is an alpha prerelease, not a stable release.** For other
versions and release notes, see [GitHub Releases](https://github.com/Sebatrop28/nova-engine/releases).

| Platform | Standalone download | Checksum |
| --- | --- | --- |
| Windows x86-64 | [ZIP](https://github.com/Sebatrop28/nova-engine/releases/download/v0.3.0-alpha/nova-v0.3.0-alpha-windows-x86_64.zip) | [SHA-256](https://github.com/Sebatrop28/nova-engine/releases/download/v0.3.0-alpha/nova-v0.3.0-alpha-windows-x86_64.zip.sha256) |
| Linux x86-64 | [tar.gz](https://github.com/Sebatrop28/nova-engine/releases/download/v0.3.0-alpha/nova-v0.3.0-alpha-linux-x86_64.tar.gz) | [SHA-256](https://github.com/Sebatrop28/nova-engine/releases/download/v0.3.0-alpha/nova-v0.3.0-alpha-linux-x86_64.tar.gz.sha256) |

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
