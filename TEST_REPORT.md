# NOVA test report

## Display Preview

- Editor tests cover aspect-preserving fit in both orientations and migration
  of saved dock layouts.
- Core and export tests cover legacy project manifests, display settings
  round-tripping, and their propagation into desktop, web, and Android bundles.

## Mechanics and 3D Levels editor

- Editor tests cover mechanic definition edits, attachment overrides, undo,
  camera preset projection, and clipping geometry at the preview near plane.
- Dock migration and translation tests include the new tabs in all five locales.
- 3D model tests cover GLB parsing, glTF dependency copying and path
  containment, OBJ triangulation and mesh construction, RON character
  animation settings, and model validation and packaging in exports.

## Character Studio, Stage / Scenario, and Environment & Workspace

- Studio tests cover PNG import, Rhai creation without overwriting an existing
  file, scene-relative Rhai and Visual Script paths, named character placement,
  undo and redo, and scene save/reopen.
- Editor tests cover migration of existing layouts and preferences and
  complete translation and placeholder coverage in all five locales.

## Editor path pickers and clipboard

On Ubuntu 22.04.5 LTS, formatting, locked workspace build, and Clippy
with warnings denied passed. The locked workspace suite passed 310 tests
(0 failed, 0 ignored). Coverage includes picker selection and cancellation,
scene save extensions, export parent folders, non-overwriting asset import,
clipboard shortcut dispatch, and the five translation catalogs.

The existing smoke test ran the runtime without a display and opened and
closed the editor under Xvfb. The smoke test does not exercise native
dialogs or verify clipboard contents. Windows coverage is provided by CI.

## Character templates, stages, and atmosphere

- Core tests cover RON round-tripping in standalone and embedded scenes, named
  spawning, preset overrides, and rejection of unsafe paths, out-of-bounds
  spawn points, invalid light intensity, and missing character templates.
- A headless runtime test checks background asset resolution, size and draw
  order, palette and sprite tint, a Rhai helper called by an entity hook,
  and an inherited Visual Script graph.
- A browser export test checks that missing stage images fail validation,
  scene-relative stage images are copied, and inherited scripts are embedded.

## Editor localization

The editor suites check that all five locales supply every catalog entry
and preserve message placeholders. Regression tests verify that cached Visual
Script validation details and editor-owned console history switch languages,
that raw console output stays unchanged, and that the RPG editor uses the
selected language for skill targets and newly generated names.

## Lantern Trail example

On Linux x86-64, the workspace suite passed 299 tests (0 failures, 0 ignored).
The headless project replay loads the village, collects Alba's lantern,
transfers to the ruins, then collects both sparks and lights the beacon.
The Linux desktop export passed the same replay, and both maps and the
ending were exercised in the windowed runtime using Mesa software rendering.
Android and WebAssembly project generation succeeded; APK and browser
execution were not tested. Browser map transfers are not supported.

## v0.3.0-alpha RPG integration

Local checks ran on Ubuntu 22.04.5 LTS (x86-64), with Rust 1.100.0.
Hosted CI provides the separate Windows result.

| Check | Local result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo build --workspace --locked` | Exit 0. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo test --workspace --locked` | 273 passed, 0 failed, 0 ignored. |
| `cargo check -p nova_runtime --target wasm32-unknown-unknown --locked` | Exit 0; compile check only. |
| `cargo tree --locked -p nova_runtime --target all --all-features --prefix none --format '{p}'` | Dependency guard found no forbidden editor or egui dependencies. |
| Standalone runtime smoke with Cargo and Rust off PATH | The Linux debug binary ran four headless Combat Lab ticks and logged the expected hazard callback. |
| `xvfb-run -a --server-args="-screen 0 1600x900x24" python3 .github/smoke_test.py` | Runtime exited successfully without a display; editor opened and closed under Xvfb after installing the CI Mesa Vulkan driver. |

RPG regression tests cover core tilemap and database editing, RPG Visual
Script compilation, tile rendering and collision, shared script state,
dialogue and choice dispatch, inventory and healing, battles, save/load,
and native map transfers. The smoke test does not visually verify the RPG
tools or translations. Browser execution and Android APK assembly were not
tested.

## Dynamic Workflow milestone integration

Tested `main` at `f30f995`, with PRs #29–#35 merged, on Ubuntu 22.04.5
LTS (x86-64) using Rust 1.100.0. The local results below do not imply a
Windows pass; consult hosted CI for Linux and Windows job results.

| Check | Local result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo build --workspace --locked` | Exit 0. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo test --workspace --locked` | 226 passed, 0 failed, 0 ignored. |
| `cargo check -p nova_runtime --target wasm32-unknown-unknown --locked` | Exit 0; compile check only. |
| `cargo tree -p nova_runtime` | No `nova_editor`, `nova_export`, `bevy_egui`, `eframe`, or `egui*` crates. |
| `cargo tree --locked -p nova_runtime --target all --all-features --prefix none --format '{p}'` | Also no matches for those crate names across targets and features. The CI guard checks the editor and egui names. |
| `xvfb-run -a --server-args="-screen 0 1600x900x24" python3 .github/smoke_test.py` | Exit 0 with the CI dependencies installed: the runtime exited without a display, and the editor opened and closed under Xvfb using Mesa llvmpipe. |

| Crate | Passed | Failed | Ignored |
| --- | ---: | ---: | ---: |
| `nova_assets` | 18 | 0 | 0 |
| `nova_core` | 31 | 0 | 0 |
| `nova_editor` | 79 | 0 | 0 |
| `nova_export` | 23 | 0 | 0 |
| `nova_runtime` | 42 | 0 | 0 |
| `nova_scripting` | 33 | 0 | 0 |
| **Total** | **226** | **0** | **0** |

The workspace suite covers manifest discovery and CLI precedence, legacy
projects, Project Manager creation and opening, recent projects and
unsaved-change protection, sibling executable lookup, Rhai and visual graph
playback state, and translations and locale persistence. Export tests
check custom asset roots and input maps in all three generated targets and
replay a custom binding in a relocated Desktop bundle.

The first local editor smoke attempt failed because the runner lacked
`mesa-vulkan-drivers`, a dependency already installed by Linux CI. Installing
it resolved the failure without changing code. No integration regression was
found by the suite.

**Not verified by this run:** Android APK assembly or device/emulator
startup, browser execution of the current WebAssembly bundle (including
Star Collector), audible playback, real-display or hardware GPU rendering,
and manual visual review of the editor or its translations. The Xvfb smoke
test checks the editor window lifecycle, not the layout or interactions.

The sections below are historical; their counts and feature notes describe
the versions tested there, not the current workspace.

## Workspace audit after PRs #1–#25

The baseline is `main` at `c52295e`; its first-parent history contains
all 25 PRs (#1 through #25). The workspace has six crates. The checks
below were run locally on Ubuntu 22.04.5 LTS (x86-64), Rust 1.100.0.
Hosted Linux and Windows results are recorded on the QA pull request;
local Linux results do not imply a Windows pass.

| Linux check | `main` at `c52295e` | QA hardening branch |
| --- | --- | --- |
| `cargo fmt --all -- --check` | Exit 0. | Exit 0. |
| `cargo build --workspace --locked` | Exit 0. | Exit 0. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. | Exit 0. |
| `cargo test --workspace --locked` | 191 passed, 0 failed. | 192 passed, 0 failed. |
| `cargo check -p nova_runtime --target wasm32-unknown-unknown --locked` | Exit 0. | Exit 0. |
| `xvfb-run -a --server-args="-screen 0 1600x900x24" python3 .github/smoke_test.py` | Exit 0. | Exit 0. |

Linux QA branch totals: 18 assets, 29 core, 62 editor, 21 export,
35 runtime, and 27 scripting. On `main`, the runtime had 34 tests; all
other crate totals were the same. In both smoke runs the runtime exited
without a display and the editor opened and closed under Xvfb using Mesa
llvmpipe (software rendering).

- **Separation:** `cargo tree -p nova_runtime --locked` contains no
  `nova_editor`, `bevy_egui`, or other egui crates.
  `cargo tree -p nova_export --locked --edges normal` contains no editor,
  runtime, Bevy, or egui crates.
- **Script boundary:** scripting tests cover rejection of imports, dynamic
  evaluation, filesystem calls, and blocking sleep, plus source, operation,
  call-depth, data-size, and host-state limits. Rhai limits are in-process,
  not OS isolation. Native script paths are validated by the scene loader
  and checked for links below the scene directory before loading.
- **Asset and export boundary:** the registry checks relative asset paths,
  file types, and sidecars. The exporter rejects links in packaged content
  and validates scene references and output placement. A native scene-loader
  regression test covers both linked parent directories and linked files
  for legacy textures; a leading `./` remains valid.
- **Determinism:** headless physics tests use manual time and compare
  frame cadences; the Star Collector replay checks event order and
  outcomes in both the source project and a relocated desktop bundle.
- **Not verified by this audit:** Android APK assembly or device/emulator
  startup, audible windowed playback, or hardware GPU rendering. Android
  tests validate project generation only; the Linux Xvfb smoke test checks
  editor window lifecycle, not visual fidelity. The Wasm compile check
  does not exercise a browser or cross-browser compatibility.

**Historical feature verification:** the sections below preserve evidence from earlier
changes. Their test totals are historical, not current workspace counts.

## Star Collector vertical slice

Run `cargo test --locked -p nova_export --test export star_collector_plays_headlessly_and_exports_to_all_targets`
(also part of workspace CI). The test checks an idle run, a winning run
through all three star triggers and laser cooldown, and a loss when the
player stops in a hazard. Winning requires touching the exit trigger that
the visual script puts in the hangar. The same replay runs in a relocated
Desktop export, and the Android and WebAssembly export commands verify
project generation and packaged asset and script contents.

This check does not build an APK or execute the Wasm in a browser. Headless
runtime checks do not validate graphics or audible output.

Earlier workspace verification on 2026-12-18: Ubuntu 22.04.5 LTS, x86-64,
Rust 1.100.0. Hosted CI runs on Linux and Windows; consult the pull request
checks for the result on each platform.

| Local check | Observed result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo build --workspace --locked` | Exit 0; built editor, runtime, exporter, and libraries. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo test --workspace --locked` | 122 passed, 0 failed: 18 assets, 28 core, 27 editor, 9 export, 24 runtime, 16 scripting. Coverage includes audio source validation and headless audio, input map compatibility, action edges, deterministic headless movement, and headless export. Two Unix-only tests cover ignored unimported paths and headless loading from a non-UTF-8 directory. See the sections below for coverage by feature. |
| `env -u DISPLAY -u WAYLAND_DISPLAY target/debug/nova_runtime --headless` | Exit 0 after loading the built-in v1 sample and updating without a display. |
| `env -u DISPLAY -u WAYLAND_DISPLAY target/debug/nova_runtime --headless --assets assets assets/scenes/textured.ron` | Exit 0 after resolving the scene's imported PNG ID and updating without a display. |
| `env -u DISPLAY -u WAYLAND_DISPLAY target/debug/nova_runtime --headless assets/scenes/scripted.ron` | Exit 0 after loading `assets/scenes/scripted.ron`, running `scripted.rhai` `on_start` and `on_update`, and updating without a display. |
| `env -u DISPLAY -u WAYLAND_DISPLAY target/debug/nova_runtime --headless assets/scenes/playable.ron` | Exit 0 without a display. A second launch with `--input-map` and valid custom bindings also exited 0; an invalid key name produced a diagnostic and exit 1. |
| `nova_runtime --headless missing-scene.ron` | Exit 1 with the scene path and an I/O error. |
| `cargo tree -p nova_runtime --locked` | No editor, `bevy_egui`, or `egui` dependencies. |
| `cargo tree -p nova_export --locked --edges normal` | No editor, runtime, Bevy, or egui dependencies. |

## Visual script runtime and export coverage

Local visual script verification on Ubuntu 22.04.5 LTS (Rust 1.100.0):

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo test --workspace --locked` | 172 passed, 0 failed: 18 assets, 29 core, 45 editor, 20 export, 34 runtime, 26 scripting. |
| `cargo check -p nova_runtime --target wasm32-unknown-unknown --locked` | Exit 0. |
| `RUST_LOG=info cargo run --locked -p nova_runtime -- --headless --ticks 3 assets/scenes/visual_scripted.ron` | Exit 0; logged `[script Runner (visual_scripted.vscript.ron)] visual script started`. |
| `cargo tree -p nova_export --locked --edges normal` | No editor, runtime, Bevy, or egui dependencies. |

- `nova_core` tests verify `.vscript.ron` path acceptance (including case-insensitive suffixes and subdirectories), backward compatibility with `.rhai`, and rejection of bare `.vscript.ron`, parent-traversing, absolute, backslash, colon, and NUL paths.
- `nova_runtime` unit and headless integration tests verify that `assets/scenes/visual_scripted.ron` loads `visual_scripted.vscript.ron`, compiles it via `compile_rhai()`, runs `on_start` and `on_update(dt)` to move and rotate `Runner`, and isolates missing, malformed, or cyclic `.vscript.ron` graphs without stopping healthy entities.
- `nova_export` integration tests verify that a scene referencing a `.vscript.ron` graph exports cleanly across desktop (including headless execution of the relocated bundle), Android (copied into `src/main/assets/`), and WebAssembly (embedded in `web_content.rs` and copied into `scenes/`), and that missing, malformed, cyclic, oversized, or `.vscript.ron` entry-scene paths are rejected before packaging.

## Combat coverage

Local combat verification on Ubuntu 22.04.5 LTS (Rust 1.100.0):

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo build --workspace --locked` | Exit 0. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo test --workspace --locked` | 164 passed, 0 failed, including 45 editor tests. |
| `cargo check -p nova_runtime --locked --target wasm32-unknown-unknown` | Exit 0. |
| `cargo tree -p nova_runtime --locked` | No editor, `bevy_egui`, or `egui` dependencies. |

The scene tests cover optional fields in v1 and v2, RON round trips, and
invalid health and damage values. Solver tests check stable contact pair order,
deduplication across solver passes, and no trigger impulse. Runtime tests
check cooldown timing and knockback across frame cadences, and the Rhai
test checks contact-hook operation limits and script damage. The Android
and Wasm export tests assert the new core source is present in both snapshots.

The headless integration test launches the checked-in Combat Lab with
`--headless --ticks 4 assets/scenes/combat.ron` without a display. It checks
that health starts at 10, that the hazard trigger and floor collision each
log once in order with health at 7, and that the additional scripted hit is
blocked by invulnerability.

## Editor combat authoring, WebAssembly export, and Play logs

Inspector and document tests cover trigger toggling and Collider removal,
Health and Damage add/edit/remove, undo/redo, invalid combat values,
keyboard range limits, and preservation of untouched fields.
Export tests check the Wasm CLI arguments, rejection of unsaved or dirty
documents, and reporting of a missing saved scene from the worker.
Play log tests exercise both background readers with stdout and stderr,
checking levels, CRLF, blank and unterminated lines, invalid UTF-8, empty
streams, and read failures.

On Ubuntu 22.04.5 LTS with Rust 1.100.0:

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo test --workspace --locked` | 189 passed, 0 failed, including 62 editor tests. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo build --workspace --locked` | Exit 0. |
| `xvfb-run -a --server-args="-screen 0 1600x900x24" python3 .github/smoke_test.py` | The editor opened and exited on a window close request; the runtime passed the display-free headless check. |

In a separate Xvfb session, a copy of the Combat Lab showed the trigger,
Health, and Damage controls. Applying Health to the hazard and saving
persisted the component. The Console showed the Rhai startup and contact
messages during Play before Stop. Export WebAssembly Bundle generated the
web project and logged success; reusing the output directory logged
`File exists` without closing the editor. The Linux screenshot
(`/tmp/nova_editor_screenshot.png`, not committed) shows the Inspector,
runtime logs, and export result. This check generated the bundle but did
not build it for a browser.

After merging direct visual-script support, the Visual Scripted Demo also
showed its attached `visual_scripted.vscript.ron` in the Inspector and its
startup message in the Console while Play was still running.

## Audio source coverage

Core tests cover RON round-trip, field defaults, v1 and v2 scenes with no
audio, and rejection of negative, above-one, and non-finite volume.
Runtime tests resolve the checked-in WAV from its sidecar, verify its
format and byte length, decode PCM, and check diagnostics for missing
and non-audio IDs. Tests also verify the one-shot and loop settings,
that disabled autoplay does not create a player, and that headless scene
spawn does not create audio players.

Deterministic headless runtime tests load both Rhai and Visual Scripts and
verify sprite clip selection, frame freezing, and audio play/stop and volume
state. Tests exercise Bevy player and settings updates with an asset server
but without the audio output plugin or hardware.

The headless integration test launches the audio scene with no display.
The equivalent command, `cargo run --locked -p nova_runtime -- --headless
--assets assets assets/scenes/audio.ron`, exited with code 0 locally.
With Xvfb and `ALSA_CONFIG_PATH=/dev/null`, the windowed scene logged
`No audio device found.`, started normally, and exited with code 0 when
its window closed. These checks do not verify audible playback.

## Desktop export coverage

`cargo test --locked -p nova_export` validates manifest versions and portable
entry paths, early failures for missing or malformed project files, missing
and invalid asset IDs, missing legacy textures in secondary scenes, acceptance
of `./`-prefixed legacy textures but not absolute paths, parent paths, or
paths with trailing separators, missing
scene-relative scripts (including for entities without sprites), and
cleanup when the copied runtime cannot verify the bundle. It also checks
that an existing output directory is not overwritten.

The desktop integration test uses the checked-in Orbital Relay textured
scene, imported PNG and sidecar, a second scene, and a script attached to the
entry scene's sprite. It invokes
the CLI, checks the export manifest and copied files, removes the source
project, relocates the bundle, and runs its platform launcher with
`--headless` and display variables unset. Removing the bundled texture
must then make the launcher fail. The existing Linux and Windows workspace
CI jobs run this test. It verifies startup and asset resolution, not
windowed rendering or graphics-driver compatibility.

## Android export coverage

`cargo test --locked -p nova_export` covers Android app ID, name, version
and SDK validation; missing assets and scripts, non-UTF-8 referenced scripts,
missing or malformed scenes, and case-mismatched imported texture sidecars.
The CLI test removes Android tool
environment variables and clears PATH, then removes the source project and
relocates the output before checking Gradle settings, NativeActivity and
export manifests, app label escaping, native runtime sources, and copied
content (including scene-relative scripts and asset sidecars).

The tests are in the existing Linux and Windows workspace CI matrix and
require no JDK, Gradle, Android SDK, or NDK. They do not build or run an APK.

## WebAssembly export coverage

- `cargo check -p nova_runtime --target wasm32-unknown-unknown --locked`
  completed without warnings. The target's normal dependency tree contains
  no `nova_editor`, `bevy_egui`, or `egui`.
- The exporter integration suite covers offline bundle generation and
  relocation by removing the source and checking the manifest, build inputs,
  bootstrap, and copied payloads. It also covers a project without assets or
  scripts, malformed scenes, missing asset and script references, and CLI
  usage errors. These tests require no Wasm toolchain or browser.
- Built a generated bundle with `sh build.sh` and wasm-bindgen 0.2.130.
  Headless Chrome 156 on Linux with SwiftShader/WebGL2 loaded the generated
  JS/Wasm and fetched and rendered the imported Orbital Relay PNG on the
  800×540 canvas. This check did not exercise keyboard input, scripting,
  animation, or audio.
- The web runtime requires HTTP and WebGL2. This earlier browser check
  used the default keyboard map; current exports also preserve a project's
  custom input map. Native CLI options and filesystem watching are
  unavailable. Audio autoplay is subject to browser policy; audible
  playback is not verified.

## Input action coverage

- `nova_core`: standalone binding maps parse custom action names, reject
  invalid keys, and round-trip as an optional project field. Frame tests
  cover opposing axes, neutral unknown actions, alternate keys, and a new
  edge after release.
- `nova_scripting`: Rhai gets the host snapshot only within the supplied
  update hook, including nested script functions. Start hooks and calls
  to the original Rust `on_update(dt)` API see neutral input.
- `nova_runtime`: the headless test runs the checked-in playable scene at
  a fixed 125 ms frame duration with both default and remapped keys. It
  checks exact positions and jump scale, one turn per action press,
  no repeated turn when held or switched to an alternate key, and a new
  turn after release and repress. The playable sample was not visually
  checked in a window.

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

On Linux, the workspace run passed five scripting unit tests and eleven
scripting integration tests. The suite exercises real `.rhai` file loading and named source,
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

### Visual scripting graph coverage

`cargo test --locked -p nova_scripting` includes graph integration tests
that round-trip RON, compile both lifecycle hooks, and run the generated
Rhai through `ScriptInstance`. They check input snapshots and press edges,
arithmetic, branching and merged flow, transform mutations, and escaped
log strings. Validation cases cover invalid RON, future versions, dangling
nodes and ports, mismatched and missing data, duplicate IDs and events,
flow/data cycles, and update-only data in start flow. Tests also check
source determinism after reordering graph records and report oversized
generated source, literals, and scopes as typed errors.

The editor tests cover undo and redo of node creation, removal, movement,
parameters, and wires; rejection of mismatched or occupied connections;
and round-tripping graph positions and unfinished drafts. A valid editor
save is parsed by `VisualScriptGraph::from_ron`, and export is compared to
the compiler output. Dock tests cover migrating layouts from before the
Visual Script tab without moving the existing tabs.

Linux verification for the Visual Script panel: `cargo fmt --all -- --check`,
`cargo build --workspace --locked`,
`cargo clippy --workspace --all-targets --locked -- -D warnings`, and
`cargo test --workspace --locked` (158 passed) exited 0. The repository's
Xvfb smoke test also passed for the headless runtime and editor open/close.
In the editor, disconnecting a branch condition displayed its validation
error, and reconnecting restored the Rhai preview. The exported demo ran
in Play mode and logged both its startup message and a Space press.
[Linux Visual Script editor screenshot](docs/evidence/linux-editor-visual-script.png).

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

## Asset Browser, Script and SpriteAnimation Inspector, and editor export

Local verification on Ubuntu 22.04.5 with Rust 1.100.0:

| Check | Observed result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo build --workspace --locked` | Exit 0. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo test --workspace --locked` | 120 passed, 0 failed. |
| `xvfb-run -a --server-args="-screen 0 1600x900x24" python3 .github/smoke_test.py` | Runtime loaded without a display; editor opened and closed cleanly under Xvfb. |

Editor tests cover PNG and audio IDs across import and refresh, undo/redo of
Sprite assignment and Script/SpriteAnimation add/edit/remove, scene
round-tripping and invalid edits, legacy layout migration, and export path
handling. Hosted Linux and Windows results are tracked on the pull request.

On Linux/X11, imported a PNG sheet and a WAV file, refreshed the registry,
assigned the sheet to the selected Sprite, and saved. Its Script path and
SpriteAnimation clip, FPS, and looping were visible in the Inspector.
File → Export Desktop Bundle logged success in the Console and used the
open scene as the exported entry while leaving the original project
manifest unchanged. A second export to the existing directory logged a
validation error in the Console and left the editor open.

![Linux editor showing imported PNG and audio IDs, Script and SpriteAnimation fields, and desktop export results](docs/evidence/linux-editor-assets-inspector-export.png)

## Viewport drag, AudioSource authoring, and editor Android export

Editor tests drive a snapped pointer drag on a child under a scaled parent:
the scene remains unchanged while the pointer is held, release creates one
undoable move, and Redo restores the final coordinates. Document tests
cover AudioSource add, field edits, clip assignment, removal, and invalid
volume rejection. Inspector tests verify that even an invalid unapplied clip
edit activates the pending-edit guard. Export tests check Android CLI arguments
and rejection of unsaved or dirty scenes. APK assembly and device startup are
outside these checks.

Local verification on Ubuntu 22.04.5 with Rust 1.100.0:

| Check | Observed result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0. |
| `cargo build --workspace --locked` | Exit 0. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Exit 0. |
| `cargo test --workspace --locked` | 144 passed, 0 failed. |
| `xvfb-run -a --server-args="-screen 0 1600x900x24" python3 .github/smoke_test.py` | Headless runtime and editor open/close both exited 0. |

On Linux/X11, dragged the Chime entity from (0, 0) to (160, 96) with
snapping and used Edit → Undo/Redo to restore both positions. Pending
Inspector edits disabled Assign to AudioSource; after Apply, assigning a
second WAV changed the clip ID and preserved Looping. After saving, the
Android exporter used the open audio scene instead of the project's default
entry and left the original manifest unchanged. Repeating the export to the
same directory reported an error in the Console without closing the editor.
Hosted Linux/Windows results are tracked on the pull request.

![Linux editor showing the snapped move handle, assigned audio clip, and Android export success](docs/evidence/linux-editor-gizmo-audio-android.png)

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
