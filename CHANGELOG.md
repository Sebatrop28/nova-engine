# Changelog

## Unreleased

- Add the [complete Spanish NOVA user guide](docs/GUIA_COMPLETA.md), with
  real editor screenshots, workflows for 2D and 3D projects, and export instructions.

## v0.4.0-alpha (prerelease)

- Add [Lantern Trail](examples/lantern_trail/), a playable two-level RPG
  example with tilemaps, NPC dialogue, a river crossing, and a headless replay
  (#43).
- Complete localization of the editor UI and editor-owned feedback in seven
  languages: English, Spanish, Portuguese, French, German, Simplified Chinese,
  and Japanese. Bundle CJK fonts for Simplified Chinese and Japanese (#44, #56).
- Browse for project folders and manifests, scenes, assets, and export paths
  in native Windows and Linux dialogs. Path fields remain editable and support
  Ctrl+V paste (#45).
- Use **Character Studio** to author reusable characters, attach Rhai or
  Visual Scripts, and place characters at named spawn points. Import stage
  backgrounds in **Stage / Scenario**, and use **Environment & Workspace** to
  preview atmosphere and lighting and customize the editor theme and workspace
  independently (#46, #47).
- Use **Animation Studio** to import PNG/GIF animations and configure triggers
  that play animations at selected moments or on actions (#48).
- Customize 3D terrain, lighting, camera, and props in the interactive
  **3D Levels** editor without changing the scene's 2D entities (#49, #51).
- Author and validate programmable Rhai mechanics for characters, NPCs, and
  the world. Store definitions per scene or project, attach them to entities
  or scenes, and override typed parameters (#50, #51).
- Import GLB, glTF, or OBJ models, and save and reuse templates in the 3D
  character library. Tune character movement and assign one of seven built-in
  animation presets or import custom GLB/glTF clips (#52, #54).
- Paint scrolling 2D tilemaps up to 512 × 512 tiles and use an Undertale-style
  camera that follows the player (#53).
- Use **Display Preview** to preview the current 2D or 3D scene in landscape
  or portrait with desktop, phone, and tablet frames and optional safe-area
  guides. Save a preset as the project's display setting for desktop, web,
  and Android exports (#55).

The [prerelease](https://github.com/Sebatrop28/nova-engine/releases/tag/v0.4.0-alpha)
targets Windows and Linux x86-64, with standalone archives and SHA-256
checksums. It is not a stable release.

## v0.3.0-alpha (prerelease)

- Use core tilemap, tileset, and RPG database models in the editor.
- Add RPG Visual Script palette entries in all five editor languages.
- Draw tilemap layers and apply tile passability in runtime physics.
- Run RPG script events against shared progression, dialogue and choices,
  inventory, party healing, turn-based battles, map transfers, and save slots.
- Include RPG project data in exports. Map transfers and filesystem save slots
  are not supported in browser exports.

The [prerelease](https://github.com/Sebatrop28/nova-engine/releases/tag/v0.3.0-alpha)
targets Windows and Linux x86-64, with standalone archives and SHA-256
checksums. It is not a stable release.

## v0.2.0-alpha (prerelease)

This is an alpha prerelease, not a stable release. See
[GitHub Releases](https://github.com/Sebatrop28/nova-engine/releases/tag/v0.2.0-alpha)
for the standalone Windows and Linux x86-64 archives and their SHA-256
checksums.

- Guard the standalone runtime against editor and egui dependencies in CI
  and smoke-test it without Cargo on Linux and Windows (#29).
- Load standalone projects from `project.ron` in the working directory or
  the directory passed to `--project DIR`, with project-relative scene and
  asset paths, inline input maps, and CLI overrides (#31).
- Add **File > Project Manager** for creating and opening projects, switching
  with unsaved-change confirmation, and reopening recent projects. Editor
  Play and Export launch the bundled sibling binaries without Cargo (#32).
- Add bounded Rhai and Visual Script controls to play or stop sprite
  animations and audio and set audio volume on the scripted entity in the
  native and WebAssembly runtimes (#30, #33).
- Package a custom project `asset_root` under bundled `assets/` and preserve
  `input_map` in Desktop, Android, and WebAssembly exports (#34).
- Add persistent English (EN), Spanish (ES), Portuguese (PT), French (FR),
  and German (DE) editor UI preferences via **View > Language** (#35).
- Record the [Dynamic Workflow integration run](TEST_REPORT.md#dynamic-workflow-milestone-integration):
  226 workspace tests passed on Linux, with no failures or ignored tests.
- Package the editor, runtime, exporter, and samples in the standalone
  archives.

The milestone run did not verify Android APK assembly or device/emulator
startup, browser execution of the current WebAssembly bundle, audible
playback, real-display or hardware GPU rendering, or manual visual review
of the editor or its translations.

## v0.1.0-alpha — 2026-12-18 (prerelease)

This is the first NOVA alpha, not a stable release. The Linux QA audit
recorded 192 passing workspace tests at the time; desktop CI covers Linux
and Windows.
The standalone runtime does not depend on the editor or egui, so desktop
game bundles do not ship the editor.

Not yet verified: Android APK assembly and device or emulator startup,
rendering on a real display or hardware GPU, audible windowed audio
playback, and Star Collector's WebAssembly execution in a real browser.
See the [test report](TEST_REPORT.md) for the scope of the checks.

- Reject link and parent traversal in legacy scene texture references and
  use the same relative path rules in runtime, editor preview, and export.
- Reconcile release-readiness evidence after PRs #1–#25; see the
  [historical audit](TEST_REPORT.md#workspace-audit-after-prs-125).
- Add [Star Collector](examples/star_collector/), a playable 2D demo that
  combines sprite-sheet animation, keyboard actions, physics, pickups,
  damage cooldowns, looping WAV audio, Rhai, and a visual-scripted exit.
  A headless integration test replays gameplay and verifies Desktop,
  Android project, and WebAssembly bundle exports.
- Add deterministic native headless keyboard replays (`--input-replay`) and
  bounded per-instance Rhai numeric state (`get_state` / `set_state`).
- Add undoable trigger, Health, and Damage authoring in the Inspector.
- Add File → Export WebAssembly Bundle for saved project scenes, using the
  background export worker and reporting results in the Console.
- Stream Play runtime output live to the Console, including logs from Rhai
  scripts and directly attached visual graphs.
- Run `.vscript.ron` visual scripts directly on scene entities in `nova_runtime`
  (native desktop, Android, and `wasm32`) by parsing `VisualScriptGraph::from_ron`,
  compiling via `compile_rhai()`, and executing inside `ScriptInstance` with full
  error isolation. Extend `Script::is_valid_path` in `nova_core` for `.vscript.ron`,
  validate and bundle `.vscript.ron` graphs across desktop, Android, and WebAssembly
  in `nova_export`, and add the `assets/scenes/visual_scripted.ron` +
  `assets/scenes/visual_scripted.vscript.ron` sample.

- Add the Visual Script dock tab for undoable node and wire editing, saving
  and reopening `.vscript.ron` drafts, live validation, Rhai preview, and
  export to a `.rhai` file for the Script component.
- Add trigger colliders, Rhai `on_collision(other_name)` and
  `on_trigger(other_name)` hooks, optional Health/Damage components, and Rhai
  self-health and damage APIs. Add the Combat Lab and `--headless --ticks N`
  for running a fixed number of simulation ticks without a window.

- Add `nova_export --target wasm` and `export_wasm` to generate a validated,
  standalone web build project, and a browser entry point in `nova_runtime`
  for `wasm32-unknown-unknown`.

- Drag the selected entity in the Scene Viewport, optionally snap it to the
  grid, and undo or redo the entire move in one step.
- Add, edit, and remove AudioSource in the Inspector and assign imported audio
  clips from the Asset Browser, all with undo/redo.
- Add File → Export Android Project for the saved project scene, with
  background execution and Console results.

- Add the docked Asset Browser for PNG and audio import and refresh, inspect
  stable asset IDs, and assign PNGs to Sprites with undo/redo.
- Add undoable Script paths and SpriteAnimation clip, FPS, and looping
  authoring in the Inspector without changing the scene format.
- Add File → Export Desktop Bundle for the current saved project scene, with
  background execution and Console results.

- Add verified user guides under `docs/` (`GETTING_STARTED.md`,
  `SCENES_AND_ASSETS.md`, `SCRIPTING_AND_INPUT.md`, and `EXPORTING.md`) and
  polish `README.md` to cover building and running `nova_editor` and
  `nova_runtime`, v2 RON scenes and `nova_assets` sidecars, Rhai scripting and
  `--input-map` remapping, and `nova_export` desktop bundles.

- Add `nova_export --target android` and `export_android` for generating a
  standalone Gradle/`cargo-ndk` project from validated NOVA content and
  Android application settings, without needing Android tooling at export time.
- Add optional scene `AudioSource` components and windowed playback from
  imported WAV, Ogg Vorbis, MP3, and FLAC assets. The runtime validates audio
  IDs even headlessly, but never opens an audio device in headless mode.
  Try the chime in `assets/scenes/audio.ron`.

- Open and save RON scenes in the editor, with the orbital relay sample
  loaded on launch.
- Add a v1 RON visual scripting graph model to `nova_scripting` with typed
  connection validation and deterministic Rhai generation for the existing
  sandbox. Nodes cover lifecycle events, input actions, arithmetic, comparison
  and branching, 2D transforms, and logging.
- Edit entity hierarchy and 2D components with undo/redo, preview sprites and
  colliders with pan/zoom and picking, and Play the current scene in the
  standalone runtime.

- Add the editor-free `nova_export` library and CLI for Linux and Windows
  desktop bundles. Validate the project, scenes, sprite assets, and script
  references, preserve sidecars, and verify the copied runtime headlessly.

- Bootstrap the workspace with independent Bevy editor and runtime binaries.
- Add an egui editor shell with a File menu and labeled placeholder panels.
- Make editor panels dockable and resizable, restore their layout on startup,
  and add View → Reset Layout.
- Show live Bevy logs in the Console with level filtering and clearing.
- Add bounded command history, Edit menu actions, and Ctrl+Z/Ctrl+Y
  (also Ctrl+Shift+Z) bindings for future editor commands.
- Add shared RON project data and an isolated Rhai evaluation library.
- Add bounded Rhai script instances with file/source loading, start and
  update hooks, entity-local 2D transforms, buffered logs, and typed errors.
- Add the independent `nova_assets` registry for PNG and audio imports, with
  stable IDs stored in RON sidecars that follow files on rename or move.
- Add Linux CI and initial project planning and verification documents.
- Add v1 RON scene files with persistent entity IDs, hierarchy, 2D
  transforms, sprites, and cameras; preserve loading of bootstrap project data.
- Render a standalone sample or a scene passed on the runtime command line.
- Render imported PNG sprites by stable asset ID in the standalone runtime.
  V1 scenes and projects migrate to scene v2 while retaining legacy texture paths.
- Add optional 2D rigid bodies and box/circle colliders to scene v2 and
  preserve them when loading v1 scenes. The Physics Lab sample demonstrates
  falling and colliding bodies in the fixed-step runtime.
- Add optional scene sprite animation with sheet grids or explicit frame
  rectangles, named clips with FPS and looping, and deterministic fixed-step
  playback in the standalone runtime. The animated scene shows looping and
  one-shot clips; existing v1 and v2 scenes still load unchanged.
- Build and test the workspace on Linux and Windows in CI with Rust build caching.
- Smoke-test the headless runtime on both runners and editor startup and clean window close on Linux using a virtual display.
- Add an optional `Script` component to `nova_core::scene` (additive with `#[serde(default)]` for v1/v2 compatibility) and integrate `nova_scripting` into `nova_runtime` to run `on_start` and `on_update(dt)`, mutate entity 2D transforms, and report script errors without panicking. Add the `assets/scenes/scripted.ron` + `assets/scenes/scripted.rhai` sample scene.
- Add keyboard input actions with default bindings and optional RON maps.
  Rhai update hooks can read held actions, press edges, and two-way axes.
  The playable sample shows player-controlled movement and action edges.
