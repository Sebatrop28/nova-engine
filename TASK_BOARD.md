# NOVA task board

Open tasks are scoped to start independently on separate branches.
Use stand-in data or fixtures rather than waiting for another specialist's
implementation; integrate through the contracts in [Architecture](ARCHITECTURE.md).
Priorities refer to the [roadmap](ROADMAP.md), not to assignments.

| ID | Area | Priority | Next task and acceptance |
| --- | --- | --- | --- |
| CORE-01 | Core Engine | P1 | Done: the shared v1 scene model supports stable IDs, hierarchy edits and versioned RON file I/O, with tests for compatibility and version dispatch. |
| ASSET-01 | Assets | P1 | Implemented in `nova_assets`: PNG and audio import with path and header validation, stable IDs in versioned RON sidecars, and rename/move tests. No core scene model or editor changes. |
| ASSET-02 | Assets | P1 | Done: scenes reference imported PNGs by stable asset ID; the standalone runtime renders them and still loads v1 scenes and legacy texture paths. |
| PLAY-01 | Gameplay | P2 | Done: Physics Lab covers fixed-step movement and collisions; the runtime advances scene-authored sprite clips and exposes keyboard action snapshots to Rhai. The playable sample and headless tests cover player movement, remapping, and press edges. |
| PLAY-02 | Gameplay | P2 | Implemented: optional 2D rigid bodies and colliders in scene v2 with v1 migration, fixed-step runtime simulation, and a Physics Lab sample demonstrating body and platform collisions. |
| PLAY-03 | Gameplay | P2 | Implemented: trigger colliders, deterministic Rhai contact callbacks, and optional Health/Damage with fixed-tick invulnerability and knockback. Combat Lab and headless tests exercise both hooks and health reduction. |
| SCRIPT-01 | Scripting | P3 | Done in `nova_scripting`, `nova_core`, and `nova_runtime`: optional `Script` scene component, runtime `on_start`/`on_update(dt)` execution with 2D transform mutation and non-panicking error reporting, sample `assets/scenes/scripted.ron` + `scripted.rhai`, and round-trip/runtime tests. |
| CORE-02 | Core Engine | P4 | The runtime loads and renders standalone 2D RON scenes, including scripted gameplay with keyboard input. Runtime project loading remains open. |
| EXPORT-03 | Export | P5 | Build the exported sample APK with an installed SDK/NDK, verify scene/assets/scripts on a device or emulator, and document mobile input and graphics constraints. |
| EXPORT-05 | Export | P5 | Expand web verification to additional browser and graphics configurations and confirm audible playback under browser autoplay policies. |
| QA-01 | QA | P0 | Add a Linux runtime smoke check that runs with no display and a dependency check that fails if the runtime acquires editor/UI dependencies. Do not touch the editor. |

QA-01 is the remaining P0 follow-up on this board.

## Completed

| ID | Area | Priority | Delivered |
| --- | --- | --- | --- |
| DOCS-01 | Docs | P6 | User guides under `docs/` (`GETTING_STARTED.md`, `SCENES_AND_ASSETS.md`, `SCRIPTING_AND_INPUT.md`, `EXPORTING.md`) and updated `README.md`, verified against the workspace CLI, RON schemas, and Rhai API on `main`. |
| EDITOR-01 | Editor | P1 | Load and save RON scenes; bind Hierarchy, Inspector, and Scene Viewport to shared scene and selection state; undo and redo scene edits; launch standalone runtime playback. |
| EDITOR-02 | Editor | P0 | Dockable desktop frame with saved layout, live Console, and a tested undo/redo command stack for future editor actions. No scene-model integration. |
| EDITOR-03 | Editor | P1 | Docked PNG/audio Asset Browser with import, refresh and undoable Sprite assignment; undoable Script and SpriteAnimation Inspector edits; native desktop export from the File menu with background execution and Console results. |
| EDITOR-04 | Editor | P1 | Drag the selected entity with optional grid snapping and one Undo/Redo step; author AudioSource and assign imported clips with undo; generate an Android project from the current saved scene on the export worker. |
| TASK-24 | Editor | P0/P2/P5 | Undoable trigger, Health, and Damage authoring in the Inspector; File → Export WebAssembly Bundle on the existing worker; live Play stdout and stderr in the Console. |
| SCRIPT-02 | Scripting | P3 | Versioned RON node graphs (`.vscript.ron`) with typed ports and deterministic Rhai generation; the Visual Script dock tab supports undoable editing, validation, preview, and `.rhai` export, and `nova_runtime`/`nova_export` directly execute, validate, and bundle `.vscript.ron` scene scripts across desktop, Android, and WebAssembly (`assets/scenes/visual_scripted.ron`). |
| PLAY-03 | Gameplay | P2 | Optional `AudioSource` components with imported audio IDs, volume, looping, and autoplay; includes a WAV chime scene and headless runtime coverage. |
| PLAY-04 | Gameplay | P2 | [Star Collector](docs/GETTING_STARTED.md#star-collector-demo) combines animation, keyboard input, physics, pickups, combat, audio, Rhai, and visual scripting. The integration test replays the mission, runs the exported Desktop bundle headlessly, and checks Android and WebAssembly generation. |
| EXPORT-01 | Export | P5 | Linux and Windows desktop export CLI with project and asset validation, native runtime bundling, launchers, and a relocatable headless sample check. |
| EXPORT-02 | Export | P5 | Android CLI and library target with config and content validation, standalone Gradle/native runtime project generation, and SDK-free workspace tests. |
| EXPORT-04 | Export | P5 | Web CLI and library target with validated project bundles, standalone Wasm build and browser bootstrap, and toolchain-free export tests. |
