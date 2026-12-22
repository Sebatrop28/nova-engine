# NOVA roadmap

NOVA aims to be a professional 2D game engine with a visual desktop editor.
The editor and exported game runtime are separate applications. Target
platforms are Linux, Windows, Android, and WebAssembly where feasible.

| Priority | Milestone | Exit criteria |
| --- | --- | --- |
| P0 | Working desktop editor | A Linux desktop editor opens with a menu, hierarchy, inspector, console, and viewport; the workspace builds, lints, and tests in CI. |
| P1 | Scene management and asset importing | Create, open, edit, and save versioned scenes; import PNGs and audio, and assign them by stable ID in the editor. Author reusable characters, stages, and atmosphere in dedicated editor panels. A dedicated project-opening UI remains open. |
| P2 | Gameplay and animation systems | Run a small 2D gameplay example with input, collision, combat, and sprite animation. |
| P3 | Scripting and visual programming | Scene entities run `.rhai` scripts and `.vscript.ron` visual graphs directly in `nova_runtime` through the bounded host API, `nova_export` validates and bundles both across desktop, Android, and WebAssembly, and the editor Visual Script tab authors `.vscript.ron` graphs with live validation, preview, and `.rhai` export. |
| P4 | Independent game runtime | Load and play the sample project in the standalone runtime without editor dependencies. |
| P5 | Desktop, Android, and web exports | The Linux and Windows CLI bundles a native runtime and verifies it headlessly. Android generates a standalone Gradle/`cargo-ndk` project; APK and device verification remain open. Web generates a standalone build for a browser with WebGL2; see the test report for coverage and open platform checks. |
| P6 | Documentation and commercial release | Publish versioned tutorials and release documentation, complete QA, and obtain owner approval before a public stable release. |

See [Project Status](PROJECT_STATUS.md) for what exists and
[Task Board](TASK_BOARD.md) for independently startable work. The
[Test Report](TEST_REPORT.md) distinguishes verified behavior from open
platform checks, including audible windowed playback and hardware GPU rendering.

The [Physics Lab](assets/scenes/physics.ron) covers the P2 collision
foundation, and the [Combat Lab](assets/scenes/combat.ron) demonstrates
contact hooks, triggers, health, and damage cooldowns. The
[animated scene](assets/scenes/animated.ron) demonstrates sprite clip
playback, the [playable scene](assets/scenes/playable.ron) demonstrates
player input, and the [audio scene](assets/scenes/audio.ron) demonstrates
autoplay of an imported WAV. [Star Collector](docs/GETTING_STARTED.md#star-collector-demo)
combines these systems with both script formats in a playable, exportable project.
