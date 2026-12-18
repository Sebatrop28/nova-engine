# NOVA technical debt

| ID | Priority | Gap and follow-up |
| --- | --- | --- |
| TD-01 | P0 | Editor rendering is manually verified; evaluate a repeatable graphical smoke test before expanding editor workflows. |
| TD-02 | P1 | The in-memory RON model has no format version or migration fixtures. Add both before promising on-disk compatibility. |
| TD-03 | P3 | Rhai has only a basic operation budget. Define host capabilities, resource bounds, and a trust model before enabling project scripts. |
| TD-04 | P5 | Only Linux/X11 is verified; native Wayland, Windows, Android, and WebAssembly are not validated by this bootstrap. |
| TD-05 | P2 | The 2D solver tests all pairs and handles only discrete, inelastic contacts. Fast bodies can tunnel, and stacks can retain small overlap. Revisit broad-phase filtering, continuous collision detection, and richer contact response if gameplay needs them. |
