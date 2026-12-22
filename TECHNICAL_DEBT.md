# NOVA technical debt

| ID | Priority | Gap and follow-up |
| --- | --- | --- |
| TD-01 | P0 | The automated Linux virtual-display smoke test covers editor startup and window close, not panel rendering, editor interactions, or hardware GPU behavior. Add automated interaction coverage and Windows graphical smoke coverage. |
| TD-02 | P1 | Scene RON is versioned and v1 migration is tested. Legacy sprite paths remain supported; converting them to asset IDs requires an import root and is not automatic. |
| TD-03 | P3 | Rhai has a bounded in-process host API, not OS-level isolation. Define the project trust policy before enabling scripts in the runtime. |
| TD-04 | P5 | CI covers Linux and Windows workspace tests and headless desktop packaging, not Windows windowed execution. Android bundle generation is tested without an SDK/NDK; APK assembly, on-device startup/graphics, touch input, and native Wayland remain unvalidated. |
| TD-05 | P2 | The 2D solver tests all pairs and handles only discrete, inelastic contacts. Fast bodies can tunnel, and stacks can retain small overlap. Revisit broad-phase filtering, continuous collision detection, and richer contact response if gameplay needs them. |
| TD-06 | P1 | The editor restores which panels are floating, but not their position or size. `egui_dock` 0.18 does not populate `WindowState::rect()`; restoring floating window geometry requires tracking it separately. |
| TD-07 | P2 | Sprite clip playback starts from the scene's selected clip; gameplay and editor clip controls are not exposed yet. Scene validation checks rectangle geometry and indices, not PNG dimensions. |
| TD-08 | P2 | Runtime audio supports scene-authored autoplay, volume, and looping only. There are no gameplay playback controls or positional attenuation. Import checks audio headers rather than decoding payloads; audible windowed playback remains unverified. |
| TD-09 | P5 | Web output requires HTTP hosting and WebGL2. It embeds the entry scene and its referenced scripts, so changing them requires rebuilding. The browser runtime has no native CLI, filesystem watching, or custom `--input-map`; it uses default keyboard bindings. Browsers may block scene audio autoplay before user interaction; audible playback and cross-browser graphics/audio are not validated. |
| TD-10 | P2 | The trigger flag lives beside the collider to keep the editor's collider shape API intact. The Inspector already supports trigger, Health, and Damage authoring; moving the flag into `Collider` would still require a coordinated change. |
