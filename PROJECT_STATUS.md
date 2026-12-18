# NOVA project status

## Bootstrap scope (P0)

- Cargo workspace with distinct editor and runtime binaries and a shared
  project model.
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
  playback. The runtime does not yet load projects.
- The [Combat Lab](assets/scenes/combat.ron) demonstrates trigger overlaps,
  solid contacts, and health reduction. Optional health and contact damage
  use fixed-tick invulnerability and knockback without editor dependencies.
  Trigger flags, Health, and Damage are authorable in the Inspector with undo/redo.
- The [audio sample](assets/scenes/audio.ron) demonstrates windowed chime
  playback by imported asset ID. Audio sources support volume, looping, and
  autoplay; headless runs validate asset IDs without opening an audio device.
- The editor loads the orbital relay sample on launch and supports New,
  Open, Save, and Save As for RON scenes. Hierarchy and Inspector operations
  are undoable. The interactive viewport previews sprites and shapes,
  shares entity selection, supports drag-to-move with optional grid snapping
  and one Undo/Redo step per drag, and launches the standalone runtime on Play.
- The Asset Browser imports and refreshes project PNGs and audio, displays
  stable IDs, and can assign imported assets to the selected Sprite or
  AudioSource with undo. The Inspector can add, edit, or remove AudioSource.
- File → Export Desktop Bundle, Export Android Project, and Export WebAssembly
  Bundle run the exporter in the background for a saved scene in a
  `project.ron` layout and report to the Console.
  A dedicated project-opening UI remains open.

## Scripting foundation (P3)

- The standalone Rhai library loads and runs bounded script instances with
  start, update, collision, and trigger hooks, local transform and self-health
  bindings, buffered logs, and typed errors. The runtime attaches scripts from
  scene entities, dispatches contact hooks at 120 Hz on entry, and runs
  `on_update` once per frame. The Inspector can add, edit, and remove
  Script paths and SpriteAnimation clips, FPS, and looping with undo/redo.
- The Visual Script tab authors `.vscript.ron` graphs with typed connections,
  undoable edits, live validation, and a read-only Rhai preview. Export
  compiled `.rhai` source and attach it through the existing Script component
  for Play mode; scenes do not load graph files directly.

## Export (P5)

- The exporter bundles and headlessly verifies the native Linux or Windows
  runtime. The Android target validates the project and generates a standalone
  Gradle/`cargo-ndk` project. APK assembly and device startup remain unverified.
- The web target generates a relocatable WebAssembly build with a browser
  bootstrap and validated project content. See the test report for browser
  coverage and technical debt for platform limitations.

## Work and health

- [Test Report](TEST_REPORT.md) records verification evidence.
- [Technical Debt](TECHNICAL_DEBT.md) tracks implementation and portability gaps.
- The [Task Board](TASK_BOARD.md) contains the next tasks; it does not claim
  that the work is assigned or underway.
- No approval is required for the bootstrap. A public stable release requires
  owner approval.
