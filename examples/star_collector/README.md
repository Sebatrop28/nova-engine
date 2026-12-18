# Star Collector: Dock 07

Fly the courier through Dock 07, retrieve all three stars, and reach the
exit beacon before the lasers burn through your hull. Use **A/D** or
**←/→** to steer and **Space** to boost from the floor. You can cross the
first two lasers quickly on the same hit cooldown; use a boost to reach
the elevated star. Relaunch after landing in either result bay to try again.

See the [NOVA Getting Started guide](../../docs/GETTING_STARTED.md#star-collector-demo)
for launch, headless replay, and Desktop, Android, and WebAssembly export commands.

| Path | Role |
| --- | --- |
| `project.ron`, `android.ron` | Export project and Android settings |
| `scenes/hangar.ron` | Dock layout, colliders, animation, audio, and script attachments |
| `scenes/courier.rhai`, `scenes/pickup.rhai` | Player controls, damage feedback, cargo, and win/loss logic |
| `scenes/beacon.vscript.ron` | Places the exit trigger and spins its beacon |
| `assets/` | Original PNG art and PCM WAV soundtrack, with imported asset sidecars |
| `replays/mission.ron` | Recorded key sequence for the deterministic winning run |
