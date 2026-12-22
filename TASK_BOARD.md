# NOVA task board

Open tasks are scoped to start independently on separate branches.
Use stand-in data or fixtures rather than waiting for another specialist's
implementation; integrate through the contracts in [Architecture](ARCHITECTURE.md).
Priorities refer to the [roadmap](ROADMAP.md), not to assignments.

| ID | Area | Priority | Next task and acceptance |
| --- | --- | --- | --- |
| EXPORT-03 | Export | P5 | Build the exported sample APK with an installed SDK/NDK, verify scene/assets/scripts on a device or emulator, and document mobile input and graphics constraints. |
| EXPORT-05 | Export | P5 | Expand web verification to additional browser and graphics configurations and confirm audible playback under browser autoplay policies. |

## Completed

| ID | Area | Priority | Delivered |
| --- | --- | --- | --- |
| DISPLAY-PREVIEW | Editor, Core, Runtime, Export | — | Localized landscape and portrait scene previews, frame presets, safe-area guides, and portable project display settings. |
| MECHANICS-EDITOR | Editor | — | Localized Rhai mechanics authoring, validation, templates, and entity/world assignment with typed overrides. |
| LEVEL3D-EDITOR | Editor | — | Localized terrain, lighting, camera, and prop authoring with interactive 3D layout previews. |
| LEVEL3D-MODELS | Core, Runtime, Export, Editor | — | Import GLB/glTF/OBJ props and tune 3D player models and action clips. |
| WORLD-EDITOR | Editor | — | Added localized Character Studio, Stage / Scenario, and Environment & Workspace panels for PNG import, script attachments, placement, spawn points, atmosphere, and theme settings. |
| WORLD-CORE | Core / Runtime | — | Added scene-local character templates, stage backgrounds and spawn points, atmosphere presets, and runtime/export support. |
| EDITOR-I18N | Editor | — | Localized remaining RPG and Visual Script labels, generated text, and editor-owned feedback in all five languages. |
| RPG integration | Editor / Runtime | — | Integrated TASK-38–41 in v0.3.0-alpha: core tile painting and database authoring, localized script nodes, and runtime rendering, collision, and RPG event dispatch. |
| CORE-01 | Core Engine | P1 | Versioned scene v2 with persistent IDs, hierarchy editing, and tested v1 compatibility. |
| CORE-02 | Core Engine | P4 | [#31](https://github.com/Sebatrop28/nova-engine/pull/31): Runtime project loading from `project.ron`, including entry scene, asset root, and input map, with CLI overrides and legacy compatibility. |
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
| EDITOR-05 | Editor | P1 | [#32](https://github.com/Sebatrop28/nova-engine/pull/32): Create and open projects, track active and recent projects, confirm before discarding unsaved changes, and resolve sibling runtime and exporter binaries. |
| PR #35 | Editor | — | [#35](https://github.com/Sebatrop28/nova-engine/pull/35): English, Spanish, Portuguese, French, and German UI with a persistent language preference. |
| TASK-24 | Editor | P0/P2/P5 | Undoable trigger, Health, and Damage authoring in the Inspector; File → Export WebAssembly Bundle on the existing worker; live Play stdout and stderr in the Console. |
| SCRIPT-02 | Scripting | P3 | Versioned RON node graphs (`.vscript.ron`) with typed ports and deterministic Rhai generation; the Visual Script dock tab supports undoable editing, validation, preview, and `.rhai` export, and `nova_runtime`/`nova_export` directly execute, validate, and bundle `.vscript.ron` scene scripts across desktop, Android, and WebAssembly (`assets/scenes/visual_scripted.ron`). |
| SCRIPT-03 | Scripting | P3 | [#30](https://github.com/Sebatrop28/nova-engine/pull/30): Bounded, per-script animation and audio commands exposed to Rhai and Visual Script graphs. The editor's add-node palette does not yet offer these nodes. |
| PLAY-03 | Gameplay | P2 | Trigger colliders, ordered Rhai contact hooks, and optional Health/Damage with fixed-tick invulnerability and knockback; Combat Lab and headless tests cover the hooks and health reduction. Optional `AudioSource` components support imported audio IDs, volume, looping, and autoplay, with a WAV chime sample and headless tests. |
| PLAY-04 | Gameplay | P2 | [Star Collector](docs/GETTING_STARTED.md#star-collector-demo) combines animation, keyboard input, physics, pickups, combat, audio, Rhai, and visual scripting. The integration test replays the mission, runs the exported Desktop bundle headlessly, and checks Android and WebAssembly generation. |
| PLAY-05 | Gameplay | P2 | [#33](https://github.com/Sebatrop28/nova-engine/pull/33): Apply Rhai and Visual Script playback commands to entity animation and audio in the native and WebAssembly runtime; cover playback state in deterministic headless tests. |
| EXPORT-01 | Export | P5 | Linux and Windows desktop export CLI with project and asset validation, native runtime bundling, launchers, and a relocatable headless sample check. |
| EXPORT-02 | Export | P5 | Android CLI and library target with config and content validation, standalone Gradle/native runtime project generation, and SDK-free workspace tests. |
| EXPORT-04 | Export | P5 | Web CLI and library target with validated project bundles, standalone Wasm build and browser bootstrap, and toolchain-free export tests. |
| PR #34 | Export | P5 | [#34](https://github.com/Sebatrop28/nova-engine/pull/34): Preserve custom project asset roots and input maps in Desktop, Android, and WebAssembly exports; replay a custom binding in a relocated Desktop bundle. |
| QA-01 | QA | P0 | [#29](https://github.com/Sebatrop28/nova-engine/pull/29): CI rejects editor and egui dependencies in the all-target, all-feature runtime graph and smoke-tests standalone runtime builds without Cargo on Linux and Windows. |
