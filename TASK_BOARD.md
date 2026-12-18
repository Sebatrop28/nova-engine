# NOVA task board

Open tasks are scoped to start independently on separate branches.
Use stand-in data or fixtures rather than waiting for another specialist's
implementation; integrate through the contracts in [Architecture](ARCHITECTURE.md).
Priorities refer to the [roadmap](ROADMAP.md), not to assignments.

| ID | Area | Priority | Next task and acceptance |
| --- | --- | --- | --- |
| CORE-02 | Core Engine | P4 | Implement runtime project loading beyond the current standalone RON scene CLI. |
| EXPORT-03 | Export | P5 | Build the exported sample APK with an installed SDK/NDK, verify scene/assets/scripts on a device or emulator, and document mobile input and graphics constraints. |
| EXPORT-05 | Export | P5 | Expand web verification to additional browser and graphics configurations and confirm audible playback under browser autoplay policies. |
| QA-01 | QA | P0 | Automate a dependency check that fails if the runtime acquires editor or egui dependencies. The display-free runtime smoke test already runs on both CI platforms, and the [audit](TEST_REPORT.md) verifies the current dependency tree. |

## Completed

| ID | Area | Priority | Delivered |
| --- | --- | --- | --- |
| CORE-01 | Core Engine | P1 | Versioned scene v2 with persistent IDs, hierarchy editing, and tested v1 compatibility. |
| ASSET-01 | Assets | P1 | PNG and audio import with path and header validation, stable IDs in versioned RON sidecars, and rename/move tests. |
| ASSET-02 | Assets | P1 | Imported PNGs resolve by stable ID in the runtime; v1 scenes and legacy texture references still load. |
| PLAY-01 | Gameplay | P2 | Scene-authored sprite animation, keyboard action snapshots, and headless tests for movement, remapping, and press edges. |
| PLAY-02 | Gameplay | P2 | Optional scene v2 rigid bodies and colliders, fixed-step simulation, and a Physics Lab sample. |
| SCRIPT-01 | Scripting | P3 | Optional `Script` scene component, bounded `on_start` and `on_update(dt)` execution with transform mutation and per-entity errors, plus the scripted scene sample and tests. |
| DOCS-01 | Docs | P6 | User guides under `docs/` (`GETTING_STARTED.md`, `SCENES_AND_ASSETS.md`, `SCRIPTING_AND_INPUT.md`, `EXPORTING.md`) and updated `README.md`, verified against the workspace CLI, RON schemas, and Rhai API on `main`. |
| EDITOR-01 | Editor | P1 | Load and save RON scenes; bind Hierarchy, Inspector, and Scene Viewport to shared scene and selection state; undo and redo scene edits; launch standalone runtime playback. |
| EDITOR-02 | Editor | P0 | Dockable desktop frame with saved layout, live Console, and a tested undo/redo command stack for future editor actions. No scene-model integration. |
| EDITOR-03 | Editor | P1 | Docked PNG/audio Asset Browser with import, refresh and undoable Sprite assignment; undoable Script and SpriteAnimation Inspector edits; native desktop export from the File menu with background execution and Console results. |
| EDITOR-04 | Editor | P1 | Drag the selected entity with optional grid snapping and one Undo/Redo step; author AudioSource and assign imported clips with undo; generate an Android project from the current saved scene on the export worker. |
| TASK-24 | Editor | P0/P2/P5 | Undoable trigger, Health, and Damage authoring in the Inspector; File → Export WebAssembly Bundle on the existing worker; live Play stdout and stderr in the Console. |
| SCRIPT-02 | Scripting | P3 | Versioned RON node graphs (`.vscript.ron`) with typed ports and deterministic Rhai generation; the Visual Script dock tab supports undoable editing, validation, preview, and `.rhai` export, and `nova_runtime`/`nova_export` directly execute, validate, and bundle `.vscript.ron` scene scripts across desktop, Android, and WebAssembly (`assets/scenes/visual_scripted.ron`). |
| PLAY-03 | Gameplay | P2 | Trigger colliders, ordered Rhai contact hooks, and optional Health/Damage with fixed-tick invulnerability and knockback; Combat Lab and headless tests cover the hooks and health reduction. Optional `AudioSource` components support imported audio IDs, volume, looping, and autoplay, with a WAV chime sample and headless tests. |
| PLAY-04 | Gameplay | P2 | [Star Collector](docs/GETTING_STARTED.md#star-collector-demo) combines animation, keyboard input, physics, pickups, combat, audio, Rhai, and visual scripting. The integration test replays the mission, runs the exported Desktop bundle headlessly, and checks Android and WebAssembly generation. |
| PLAY-05 | Gameplay | P2 | Apply Rhai and Visual Script playback commands to entity animation and audio in the native and WebAssembly runtime; cover playback state in deterministic headless tests. |
| EXPORT-01 | Export | P5 | Linux and Windows desktop export CLI with project and asset validation, native runtime bundling, launchers, and a relocatable headless sample check. |
| EXPORT-02 | Export | P5 | Android CLI and library target with config and content validation, standalone Gradle/native runtime project generation, and SDK-free workspace tests. |
| EXPORT-04 | Export | P5 | Web CLI and library target with validated project bundles, standalone Wasm build and browser bootstrap, and toolchain-free export tests. |
