# Changelog

## Unreleased

- Bootstrap the workspace with independent Bevy editor and runtime binaries.
- Add an egui editor shell with a File menu and labeled placeholder panels.
- Make editor panels dockable and resizable, restore their layout on startup,
  and add View → Reset Layout.
- Show live Bevy logs in the Console with level filtering and clearing.
- Add bounded command history, Edit menu actions, and Ctrl+Z/Ctrl+Y
  (also Ctrl+Shift+Z) bindings for future editor commands.
- Add shared RON project data and an isolated Rhai evaluation library.
- Add the independent `nova_assets` registry for PNG and audio imports, with
  stable IDs stored in RON sidecars that follow files on rename or move.
- Add Linux CI and initial project planning and verification documents.
