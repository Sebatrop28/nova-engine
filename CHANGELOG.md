# Changelog

## Unreleased

- Bootstrap the workspace with independent Bevy editor and runtime binaries.
- Add an egui editor shell with a File menu and labeled placeholder panels.
- Add shared RON project data and an isolated Rhai evaluation library.
- Add the independent `nova_assets` registry for PNG and audio imports, with
  stable IDs stored in RON sidecars that follow files on rename or move.
- Add Linux CI and initial project planning and verification documents.
- Build and test the workspace on Linux and Windows in CI with Rust build caching.
- Smoke-test the headless runtime on both runners and editor startup and clean window close on Linux using a virtual display.
