# NOVA technical debt

| ID | Priority | Gap and follow-up |
| --- | --- | --- |
| TD-01 | P0 | Editor rendering is manually verified; evaluate a repeatable graphical smoke test before expanding editor workflows. |
| TD-02 | P1 | Scene RON is versioned and v1 migration is tested. Legacy sprite paths remain supported; converting them to asset IDs requires an import root and is not automatic. |
| TD-03 | P3 | Rhai has only a basic operation budget. Define host capabilities, resource bounds, and a trust model before enabling project scripts. |
| TD-04 | P5 | Only Linux/X11 is verified; native Wayland, Windows, Android, and WebAssembly are not validated by this bootstrap. |
