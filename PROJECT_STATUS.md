# NOVA project status

The editor localizes its interface and editor-owned feedback in seven
languages: English, Spanish, Portuguese, French, German, Simplified Chinese,
and Japanese. Names and text already saved in projects, and diagnostics
received from the runtime or exporter, are unchanged.

Open **View → Display Preview** to see the current scene through its game
camera in a desktop, phone, or tablet frame. Switch between landscape and
portrait and optionally show an approximate safe area. **Use for project**
saves the orientation and reference resolution for Play and exports.

Use **View → Mechanics** to create and validate scene-local or project-wide Rhai mechanics,
attach them to selected entities or the world, and override parameters.
Use **View → 3D Levels** to customize terrain, sky, camera, and props. The
Viewport shows the 3D layout for enabled scenes and retains its 2D view
otherwise. Apply panel edits before using Play or saving the scene.

Use **Import 3D object** or **Import character model** to copy a GLB, glTF,
or OBJ into the project. Keep glTF's external buffers and textures beside
or below the model before importing. OBJ imports geometry only; use GLB or
glTF for embedded materials and animation clips. In **3D character**, tune
position, rotation, scale, and speed, orbit or zoom the live model, and
assign named clips to actions with loop and speed settings. The runtime
uses the movement bindings for walking, the `attack` binding (F if unset)
for attack, and `interact` or the normal `action` binding (E or Enter by
default) for the interaction animation. This does not add 3D NPC logic
or collision physics.

Scene RON supports reusable character templates, stage backgrounds and spawn
points, and atmosphere presets with per-scene overrides. Use the editor's
View menu to open Character Studio, Stage / Scenario, or Environment &
Workspace. These panels edit the same scene data used by the runtime and
exporters, with a live viewport preview. See
[Character templates, stages, and atmosphere](ARCHITECTURE.md#character-templates-stages-and-atmosphere).

## v0.3.0-alpha (prerelease)

The RPG integration connects the editor's map and database panels, localized
Visual Script nodes, and the runtime's tilemaps and RPG systems. Native games
support map transfers and filesystem saves; browser exports do not.
See the [integration checks](TEST_REPORT.md#v030-alpha-rpg-integration).
The [Lantern Trail example](examples/lantern_trail/) demonstrates the native
two-map workflow with dialogue, shared RPG switches, and a playable ending.

The standalone Windows and Linux bundles are for an alpha prerelease only;
a public stable release requires owner approval.

## v0.1.0-alpha (prerelease)

The [first alpha](CHANGELOG.md#v010-alpha--2026-12-18-prerelease) covers the
desktop editor, standalone 2D runtime, scene and asset pipeline, Rhai and
visual scripts, and Desktop, Android project, and WebAssembly bundle exports.
The runtime has no dependency on the editor or egui; editor Play launches it
as a separate process.

The [Dynamic Workflow integration run](TEST_REPORT.md#dynamic-workflow-milestone-integration)
recorded 226 passing workspace tests on Linux, with none failed or ignored.
CI covers Linux and Windows, including headless runtime smoke checks on
both and an editor startup/close check under Xvfb on Linux.

**Not yet verified:** Android APK assembly and device or emulator startup,
real-display or hardware GPU rendering, audible windowed audio playback, and
running Star Collector's WebAssembly build in a real browser. Android and
WebAssembly export tests verify project generation, not execution on those
targets. This is an alpha, not a stable release.

## Bootstrap scope (P0)

- Six workspace crates: `nova_assets`, `nova_core`, `nova_editor`,
  `nova_export`, `nova_runtime`, and `nova_scripting`. The runtime binary
  does not depend on the editor or egui.
- The Linux editor provides a native window with dockable, resizable Hierarchy,
  Inspector, Scene Viewport, Asset Browser, Console, and Visual Script tabs. Layout is
  restored on startup and can be reset from View → Reset Layout.
- The Console shows Bevy application and engine logs, plus live output from
  the child runtime during Play, with a level filter and a Clear button.
  The command history supports Ctrl+Z and Ctrl+Y or
  Ctrl+Shift+Z; Undo and Redo are disabled until an editor action adds a
  command.

## Scene foundation (P1 and P4)

- Core saves and loads versioned RON scene files with persistent entity IDs,
  hierarchy editing, local 2D transforms, sprites, and cameras.
- The standalone runtime renders the built-in orbital relay scene or a
  supplied scene file, including PNG sprites resolved by stable asset ID,
  and still runs a one-update headless smoke check.
  It also simulates authored 2D rigid bodies and colliders at a fixed
  rate; the Physics Lab scene demonstrates them. The animated scene
  demonstrates fixed-step sprite-sheet clips with looping and one-shot
  playback. The standalone runtime loads `project.ron` from the working
  directory or a directory selected with `--project`. It supports an entry
  scene, a custom asset root, and an inline input map while preserving
  standalone scene launches and legacy projects with embedded scenes.
- The [Combat Lab](assets/scenes/combat.ron) demonstrates trigger overlaps,
  solid contacts, and health reduction. Optional health and contact damage
  use fixed-tick invulnerability and knockback without editor dependencies.
  Trigger flags, Health, and Damage are authorable in the Inspector with undo/redo.
- The [audio sample](assets/scenes/audio.ron) configures a windowed chime
  by imported asset ID. Audio sources support volume, looping, and autoplay.
  Rhai and Visual Scripts can switch or stop an entity's animation and
  start, stop, or adjust the volume of its audio.
  Headless runs validate asset IDs without opening an audio device; the QA
  audit does not verify audible playback or hardware GPU rendering.
- The editor loads the orbital relay sample on launch and supports New,
  Open, Save, and Save As for RON scenes. Hierarchy and Inspector operations
  are undoable. The interactive viewport previews sprites and shapes,
  shares entity selection, supports drag-to-move with optional grid snapping
  and one Undo/Redo step per drag, and launches the standalone runtime on Play.
- The Asset Browser imports and refreshes project PNGs and audio, displays
  stable IDs, and can assign imported assets to the selected Sprite or
  AudioSource with undo. The Inspector can add, edit, or remove AudioSource.
- File → Project Manager opens, creates, and switches projects, remembers
  recent projects, and asks before discarding unsaved changes. Editor Play
  and export prefer bundled sibling executables before searching `PATH`.
  Editor asset browsing and Play still use the conventional project
  `assets/` directory; Play does not explicitly pass the open project to
  the runtime for input-map resolution.
- View → Language switches among the seven supported editor languages and
  saves the preference.
- File → Export Desktop Bundle, Export Android Project, and Export WebAssembly
  Bundle run the exporter in the background for a saved scene in a
  `project.ron` layout and report to the Console.

## Scripting foundation (P3)

- The standalone Rhai library loads and runs bounded script instances with
  start, update, collision, and trigger hooks, local transform and self-health
  bindings, buffered logs, and typed errors. The runtime attaches both `.rhai`
  scripts and `.vscript.ron` visual script graphs from scene entities (natively,
  on Android, and on `wasm32`), compiling visual graphs via `compile_rhai()`
  into the same sandboxed `ScriptInstance` with full error isolation. Contact
  hooks dispatch at 120 Hz on entry and `on_update` runs once per frame. The
  [Visual Scripted Demo](assets/scenes/visual_scripted.ron) demonstrates direct
  `.vscript.ron` execution. The Inspector can add, edit, and remove Script
  paths and SpriteAnimation clips, FPS, and looping with undo/redo.
- The Visual Script tab authors `.vscript.ron` graphs with typed connections,
  undoable edits, live validation, a read-only Rhai preview, and optional `.rhai`
  export. Saved `.vscript.ron` graphs can also be attached directly through the
  Script component for runtime execution and export. Playback nodes work in
  saved graphs but are not available in the editor's add-node palette.

## Export (P5)

- [Star Collector](docs/GETTING_STARTED.md#star-collector-demo) brings
  animation, physics, combat, pickups, audio, input, and both script
  formats together in one playable project. The headless integration test
  plays it from source and from a relocated Desktop export, and checks
  Android and WebAssembly project generation.
- The exporter bundles and headlessly verifies the native Linux or Windows
  runtime. The Android target validates the project and generates a standalone
  Gradle/`cargo-ndk` project. APK assembly and device startup remain unverified.
- The web target generates a relocatable WebAssembly build with a browser
  bootstrap and validated project content. See the test report for browser
  coverage and technical debt for platform limitations.
- Desktop, Android, and WebAssembly exports package files from the
  configured `asset_root` under bundled `assets/` and preserve the
  project's `input_map`. A custom binding is tested in a relocated desktop
  bundle; Android and browser execution are not covered by that test.

## Work and health

- The [test report](TEST_REPORT.md) records the milestone integration run
  after PRs #29–#35. CI also checks the runtime dependency tree and
  smoke-tests the standalone runtime without Cargo on Linux and Windows.
- [Technical Debt](TECHNICAL_DEBT.md) tracks implementation and portability gaps.
- The [Task Board](TASK_BOARD.md) contains the next tasks; it does not claim
  that the work is assigned or underway.
- No approval is required for the bootstrap. A public stable release requires
  owner approval.
