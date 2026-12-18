# NOVA project status

## Bootstrap scope (P0)

- Cargo workspace with distinct editor and runtime binaries, a shared project
  model, and an isolated Rhai evaluation crate.
- The Linux editor provides a native window, a File → Quit action, and
  placeholder hierarchy, inspector, console, and viewport panels.
- The runtime can open a blank desktop window or run one Bevy update without
  a window. It does not play scenes or run a game.
- Project data round-trips through RON in memory. There is no project-opening,
  persistence, importing, gameplay, script integration, or export UI yet.

## Work and health

- [Test Report](TEST_REPORT.md) records verification evidence.
- [Technical Debt](TECHNICAL_DEBT.md) tracks implementation and portability gaps.
- The [Task Board](TASK_BOARD.md) contains the next tasks; it does not claim
  that the work is assigned or underway.
- No approval is required for the bootstrap. A public stable release requires
  owner approval.
