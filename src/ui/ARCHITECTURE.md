<!-- Copyrights to Andrea Bodei 2026-2036 www.andreabodei.com -->
# Ztop terminal interface — architecture

**Folder:** `System/Ztop/src/ui/`

**Authors:** INFRA AI OU (main author), with the help of Haxor AI OU and Yameveo.

The Rust module `ui` of Ztop: it draws one metrics `Snapshot` and the
interface state (`AppState`) into a terminal frame. It holds no data of its
own and performs no I/O beyond drawing; `main.rs` owns the terminal and calls
it on every refresh and key press.

## Technology

- `ratatui` widgets (blocks, paragraphs, tables) on the `crossterm` backend
  set up by `main.rs`.
- `unicode-width` and `unicode-segmentation` so that truncated names keep
  whole graphemes and the right terminal width.

## Contents

| File | Role |
| --- | --- |
| `mod.rs` | `prepare_frame` (lays out the panels for the terminal size and clamps scrolling and GPU pages) and `draw`: header, CPU panel (per-core bars, core and thread counts, temperature), memory panel (RAM and swap), one panel per GPU (utilisation, peak, VRAM, temperature, for Radeon also power and the RAM a unified-memory GPU borrows, stale or unavailable state, pages when they do not fit), the disk panel (up to four disks, the fullest first when rows run out), the process table, the filter line and the help overlay. Compact variants for short terminals; below 40 columns or 10 rows it shows a "terminal too narrow/short" message. |
| `bars.rs` | `bar_spans`: the horizontal usage bar widget. |
| `table.rs` | The process table: PID, user, CPU %, RAM %, GPU %, VRAM and command, with the active sort column marked; the user, GPU and VRAM columns appear only from 60, 70 and 76 columns; the filter is applied before the row limit and scrolling. |
| `tests.rs` | Interface tests that render into a `ratatui` `TestBackend`: size limits, panel order and row budget, column breakpoints, sort marker, filtering and scrolling, Unicode truncation, GPU states, disk panel shapes and capacities, help text. |

## How it works

The layout follows the width and height rules of
[SPEC §9](../../SPEC.md#9-layout-and-width-rules). Below 22 rows the CPU,
memory and GPU panels shrink to one line each and the disk panel is left out.
Otherwise eight rows stay reserved for processes, per-core rows
take the flexible space first, then GPU panels (several per page when they
fit), then the disk panel, and the process table gets what is left.
`prepare_frame` runs before each draw and key so that scrolling and GPU pages
stay within bounds. Key handling is not here: `input.rs` changes `AppState`,
and the next draw shows the result.

## Related documents

- [SPEC §8](../../SPEC.md#8-keyboard-interaction): keys and their effects.
- [README](../../README.md): screen layout and key bindings for users.

Copyright (c) 2026-2036 Andrea Bodei — www.andreabodei.com
