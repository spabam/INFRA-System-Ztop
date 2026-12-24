<!-- Copyrights to Andrea Bodei 2026-2036 www.andreabodei.com -->
# Ztop source code — architecture

**Folder:** `System/Ztop/src/`

**Authors:** INFRA AI OU (main author), with the help of Haxor AI OU and Yameveo.

The Rust source of the `ztop` binary (crate `ztop`, edition 2021), following
the module layout of [SPEC §10](../SPEC.md#10-module-layout). `main.rs` reads
the command line and the optional configuration file, then either prints JSON
and exits or runs the terminal interface: `metrics` collects a snapshot,
`ui` draws it, and `input` turns keys into changes of the interface state in
`app`. Rust unit tests sit next to the code in `#[cfg(test)]` modules.

## Technology

- Rust 2021 with the toolchain pinned to 1.88.0 (`../rust-toolchain.toml`).
- `clap` (derive) for the command line, `toml` and `serde` for the
  configuration file, `serde_json` for the JSON modes, `anyhow` for errors.
- `crossterm` for raw mode, the alternate screen and key events; `ratatui`
  for drawing; `unicode-segmentation` for grapheme-safe editing.

## Contents

| File | Role |
| --- | --- |
| `main.rs` | Entry point: parses the command line, applies the configuration file, hands `--json`/`--json-stream` to `output.rs`, otherwise enters raw mode and the alternate screen (restored on exit by a drop guard) and runs the event loop: waits for a key, a resize, the next refresh tick or the next GPU sample, whichever comes first; while paused, GPU sampling stops too. |
| `cli.rs` | `clap` definition with help texts and validated ranges: `--refresh` (0.25 to 5 s), `--sort`, `--top` (1 to 200), `--filter`, `--no-gpu`/`--gpu`, `--no-pid-gpu`/`--pid-gpu`, `--no-temp`/`--temp`, `--gpu-peak-hold` (0 to 30 s), `--json`, `--json-stream`, `--count`, `--config`, `--no-config`, `--verbose`. |
| `config.rs` | Optional `~/.config/ztop/config.toml` (`$XDG_CONFIG_HOME` honoured, or `--config PATH`): unknown keys are rejected; an explicitly given flag beats the file, and the file beats the built-in default. |
| `app.rs` | `AppState`: sort mode, pause, refresh interval, process count, help, filter and search editing, process scrolling and GPU pages; `process_matches` (case-insensitive match on command, user or PID). |
| `input.rs` | `handle_key`: key presses as tested state transitions (quit, sort, refresh rate, pause, help, search with grapheme-aware editing, scrolling, GPU pages), returning whether to quit, redraw or re-sort. |
| `output.rs` | Headless output: `--json` prints one pretty snapshot after a warm-up sample, `--json-stream` one compact JSON object per line at the refresh interval (optionally `--count` of them); a closed pipe ends the stream cleanly. |

## Subfolders

| Folder | Summary |
| --- | --- |
| [`metrics/`](metrics/ARCHITECTURE.md) | The `Collector` and the JSON `Snapshot` (schema version 2): CPU and memory through `sysinfo` with a minimal process refresh, CPU temperature from hwmon or thermal zones, NVIDIA GPUs through NVML and AMD Radeon GPUs through sysfs and DRM file information with a 250 ms cadence, peak hold and a private-runtime fallback, processes with GPU columns and sorting, and the disk probe. |
| [`ui/`](ui/ARCHITECTURE.md) | The `ratatui` drawing of a snapshot: header, CPU, memory, GPU and disk panels, the process table with width breakpoints, filter line and help overlay, a compact layout for short terminals, and the interface tests on a test backend. |

## How it works

Nothing here runs as a service: `ztop` is started by a user in a terminal or
by a script with `--json`/`--json-stream`. It reads kernel interfaces and NVML
only and needs no privilege for its default view. `cargo build --release`
(through `../installer.sh`) compiles this folder into the single binary. Every
file of `src/`, this document included, is part of the module's source
fingerprint in `../vantage-module.json`, so a change here makes the VANTAGE
platform installer rebuild Ztop.

## Related documents

- [SPEC](../SPEC.md): the engineering contract this code implements (CLI,
  configuration, JSON schema, layout, cost budget).
- [README](../README.md): features, usage and key bindings.

Copyright (c) 2026-2036 Andrea Bodei — www.andreabodei.com
