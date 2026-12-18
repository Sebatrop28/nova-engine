# NOVA technical debt

| ID | Priority | Gap and follow-up |
| --- | --- | --- |
| TD-01 | P0 | The Linux virtual-display smoke test covers editor startup and window close, not panel rendering or editor interactions; those still need manual verification. Add Windows graphical smoke coverage. |
| TD-02 | P1 | Scene RON is versioned and v1 migration is tested. Legacy sprite paths remain supported; converting them to asset IDs requires an import root and is not automatic. |
| TD-03 | P3 | Rhai has only a basic operation budget. Define host capabilities, resource bounds, and a trust model before enabling project scripts. |
| TD-04 | P5 | CI covers Linux and Windows workspace builds and tests, not Windows desktop execution or packaging. Native Wayland, Android, and WebAssembly are not validated. |
