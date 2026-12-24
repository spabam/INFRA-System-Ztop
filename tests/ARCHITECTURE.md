<!-- Copyrights to Andrea Bodei 2026-2036 www.andreabodei.com -->
# Ztop tests — architecture

**Folder:** `System/Ztop/tests/`

**Authors:** INFRA AI OU (main author), with the help of Haxor AI OU and Yameveo.

Tests of Ztop that are not Rust unit tests: checks of the built binary through
a pseudo-terminal, the release-version automation, and (in `shell/`) the
installer and the ramcleaner companion. The Rust unit tests live next to the
code in `../src/` and run with `cargo test`. CI (`../.github/workflows/ci.yml`)
runs all of them.

## Technology

- Python `unittest` with `pty`, `termios` and `subprocess` against the release
  binary (`ZTOP_TEST_BIN`, default `target/release/ztop`).
- Bash fixture test of `scripts/version.sh` in a temporary folder.

## Contents

| File | Role |
| --- | --- |
| `runtime.py` | Runs the built binary with `--no-config --no-gpu --no-temp`: NDJSON streaming and `--count`, clean exit on a closed pipe, process rows without threads, whole-degree or null disk temperatures, the filter, and Ctrl-C during search restoring the terminal |
| `version.sh` | Builds a fixture checkout and checks that `scripts/version.sh` rejects invalid versions, bumps all five version places, and refuses to bump or pass `--check` when the ramcleaner version drifts |
| `.sast-suppressions` | Reviewed SAST false positive: an invalid device path used as rejected test input |

## Subfolders

| Folder | Summary |
| --- | --- |
| [`shell/`](shell/ARCHITECTURE.md) | Fixture-only `unittest` tests of `installer.sh` (NVIDIA and AMD Radeon checks, checkout ownership, build permissions, `--build-only`) and of `ztop-ramcleaner` (tiers, cooldowns, swap recovery, suspension), using stub commands and fake `/proc` and cgroup trees. |

## How it works

`runtime.py` needs a release build, so CI runs it after `cargo build --release`
as `ZTOP_TEST_BIN=./target/release/ztop python tests/runtime.py`.
`tests/version.sh` and the `shell/` tests need no build.

Copyright (c) 2026-2036 Andrea Bodei — www.andreabodei.com
