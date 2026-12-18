# Changelog

## Unreleased

- Bootstrap the workspace with independent Bevy editor and runtime binaries.
- Add an egui editor shell with a File menu and labeled placeholder panels.
- Add shared RON project data and an isolated Rhai evaluation library.
- Add the independent `nova_assets` registry for PNG and audio imports, with
  stable IDs stored in RON sidecars that follow files on rename or move.
- Add Linux CI and initial project planning and verification documents.
- Add v1 RON scene files with persistent entity IDs, hierarchy, 2D
  transforms, sprites, and cameras; preserve loading of bootstrap project data.
- Render a standalone sample or a scene passed on the runtime command line.
- Add optional 2D rigid bodies and box/circle colliders to V1 scenes.
  Simulate them at a fixed rate in the standalone runtime and demonstrate
  falling and colliding bodies in the Physics Lab sample.
- Build and test the workspace on Linux and Windows in CI with Rust build caching.
- Smoke-test the headless runtime on both runners and editor startup and clean window close on Linux using a virtual display.
