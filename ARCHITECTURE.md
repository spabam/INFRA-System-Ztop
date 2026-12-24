<!-- Copyrights to Andrea Bodei 2026-2036 www.andreabodei.com -->
# Ztop — architecture

**Folder:** `System/Ztop/`

**Authors:** INFRA AI OU (main author), with the help of Haxor AI OU and Yameveo.

Ztop is a terminal system monitor for Linux written in Rust, in the style of
`top`/`htop`, that treats NVIDIA and AMD Radeon GPU and VRAM usage as
first-class metrics next to CPU, RAM, swap, temperatures, physical disks and
the most demanding processes. It reads NVML directly, so it works where `btop`
fails with some NVIDIA drivers, and reads Radeon cards from the kernel's
sysfs and DRM files. It also carries `ztop-ramcleaner`, an optional
memory-management companion that is installed separately. Ztop is its own git
repository with its own `AGENTS.md` and `CLAUDE.md`; in VANTAGE it is the
platform installer module `ztop` (group `system`). It has no MUUUUI tab: it is
a command-line tool used from a terminal.

## Technology

- Rust 2021, toolchain pinned to 1.88.0 (`rust-toolchain.toml`,
  `rust-version = "1.88"`); release profile with thin LTO, one codegen unit
  and stripped symbols.
- `ratatui` and `crossterm` for the terminal interface; `clap` for the command
  line; `serde`, `serde_json` and `toml` for JSON output and the configuration
  file; `anyhow`; `unicode-width` and `unicode-segmentation` for column widths.
- `sysinfo` 0.38 for CPU, memory and processes, refreshed with a minimal
  process refresh (kept at 0.38 or lower for the pinned compiler).
- `nvml-wrapper` and `nvml-wrapper-sys` for NVIDIA telemetry, loaded at run
  time from `libnvidia-ml.so` or `libnvidia-ml.so.1`; `libc` for `statfs`.
- Linux kernel interfaces only for disks, temperatures and AMD Radeon GPUs:
  `/sys/block`, `/proc/self/mountinfo`, hwmon, thermal zones, `/sys/class/drm`
  and `/proc/<pid>/fdinfo`; no `libsensors`, `nvidia-smi`, `radeontop`,
  `libdrm`, `lsblk`, `df` or udev at run time.
- Bash for the installer and the ramcleaner companion; Python `unittest` and
  Bash for the tests outside Cargo; GitHub Actions for CI.

## Contents

| File | Role |
| --- | --- |
| `Cargo.toml`, `Cargo.lock` | Crate `ztop`: version (the version source of the module), dependencies, release profile; the lock file pins every dependency |
| `rust-toolchain.toml` | Pins Rust 1.88.0 with the minimal profile |
| `installer.sh` | Builds and installs Ztop: bootstraps missing packages and the pinned toolchain, builds in release mode as the invoking user (never as root) in `~/.cache/ztop-target` or `CARGO_TARGET_DIR`, installs `$PREFIX/bin/ztop` (default `/usr`), checks NVIDIA support; `--check`, `--build-only` (with `ZTOP_BUILD_OUTPUT`), `--uninstall`, `--install-ramcleaner`, `--uninstall-ramcleaner`, `--install-ramcleaner-tuning`. Restores ownership of the checkout to the installing user at start and exit |
| `vantage-module.json` | Installer manifest of module `ztop`: order 190, phase `host-after`, privilege `user`, a build entry point (`installer.sh --build-only`), the version regex on `Cargo.toml`, a content fingerprint of the build inputs, the files copied into a staged build (`build_copy`) and the installed check (`ztop --version`) |
| `README.md` | User guide: features, installation, command line, JSON output, key bindings, data sources, configuration, versioning, status |
| `SPEC.md` | Current engineering contract: scope, GPU behaviour, data sources, sorting, CLI, configuration, JSON schema 2, layout rules, module layout, refresh cost budget, release and installer verification, checkout ownership |
| `RELEASE.md` | Release checklist (automated, manual hardware, companion, performance checks) and recorded validation runs |
| `CHANGELOG.md` | Release history (Keep a Changelog format) |
| `CLAUDE.md`, `AGENTS.md` | Agent instructions: versioning, mandatory ownership of the whole checkout by its owning user, toolchain and performance guards, copyright and SAST rules |
| `LICENSE.md` | Proprietary licence of the software |
| `LICENSE-MIT`, `LICENSE-APACHE` | MIT and Apache-2.0 texts named by `license = "MIT OR Apache-2.0"` in `Cargo.toml` |
| `COPYRIGHT` | Copyright notice for files that cannot hold a comment |
| `.gitignore` | Ignores `/target`, caches, local agent settings, secrets and local databases |

## Subfolders

| Folder | Summary |
| --- | --- |
| [`src/`](src/ARCHITECTURE.md) | The Rust source of the `ztop` binary: entry point and event loop, command line, configuration file, interface state, key handling and the JSON modes, with the `metrics/` collector (CPU, memory, temperatures, NVML GPUs, processes, disks) and the `ui/` drawing of panels and the process table. Every file in it is part of the module's source fingerprint. |
| [`ramcleaner/`](ramcleaner/ARCHITECTURE.md) | The optional `ztop-ramcleaner` companion (Bash, run by root from cron every 10 minutes): cgroup memory reclaim, memory compaction and an off-by-default swap-partition recycle with recovery, all in preview mode until enabled; its configuration, cron, logrotate and optional sysctl files. |
| [`scripts/`](scripts/ARCHITECTURE.md) | `version.sh`, which prepares a release and keeps the five version places consistent, and an identical copy of the shared VANTAGE installer progress helper. |
| [`tests/`](tests/ARCHITECTURE.md) | Tests outside Cargo: terminal and streaming checks of the release binary (`runtime.py`), the version automation (`version.sh`), and fixture-only tests of the installer and ramcleaner in `shell/`. |
| [`.github/`](.github/ARCHITECTURE.md) | The CI workflow: formatting, clippy, debug and release tests, shell and version checks, fixture tests, installer dry run, release build with a JSON smoke test. |
| `.claude/` | Local agent settings, ignored by git. No ARCHITECTURE.md: tool configuration, not part of the product. |

## Source code

`src/` follows the module layout of [SPEC.md §10](SPEC.md#10-module-layout):
`main.rs` reads the command line and configuration and either runs the JSON
modes (`output.rs`) or the terminal event loop, in which
[`metrics/`](src/metrics/ARCHITECTURE.md) collects one snapshot per refresh
(GPUs every 250 ms, disks through [`metrics/disk/`](src/metrics/disk/ARCHITECTURE.md)),
[`ui/`](src/ui/ARCHITECTURE.md) draws it and `input.rs` changes the interface
state in `app.rs`. Rust unit tests sit next to the code in `#[cfg(test)]`
modules; the interface tests are in `ui/tests.rs`. The file-by-file
description is in [src/ARCHITECTURE.md](src/ARCHITECTURE.md).

## How it works

**Runtime.** `ztop` is a single binary with no service and no daemon. In
interface mode it polls input at most every 100 ms and collects all metrics on
each refresh tick (default 1 second, 0.25 to 5 seconds); GPU sampling runs
every 250 ms while not paused. `--json` and `--json-stream` serve scripts and
monitoring. NVML is loaded at run time and AMD Radeon cards are found in
`/sys/class/drm`: without either the GPU panel shows `n/a`, and `--no-gpu`
skips both. Per-process GPU utilisation may need root or `CAP_SYS_ADMIN` on
NVIDIA, depending on the driver; on Radeon an unprivileged user sees their own
processes and root sees all. The optional private NVML runtime is
looked up in `$PREFIX/lib/ztop/nvml/<driver-version>/`. The steady-state budget
is under 1% CPU on a host with 8 logical cores at 1 Hz, which is why the
process refresh stays minimal.

**Build, install and update.** The platform installer declares Ztop's build
entry point and starts it in parallel with the other independent module builds
of the run, as an unprivileged user from a staged copy of the build inputs; it
verifies the version and checksum of the result and then publishes the
executable, without starting a second Cargo build at deployment. Because Ztop
has no VANTAGE version file, the platform compares the `Cargo.toml` version
plus the fingerprint of its build inputs (`installer.sh`, `Cargo.*`,
`rust-toolchain.toml`, `README.md`, the licence texts and `src/`) and checks
that `ztop --version` still reports it. Run on its own, `installer.sh` takes
the VANTAGE installation lock, reports progress to MUUUUI **Admin → Updates**
and records `ztop` in `/var/lib/vantage/installed-versions.tsv`.

**Version.** `Cargo.toml` holds the version (`MAJOR.MINOR.PATCH` with UTC
`+YYYYMMDD.HHMM` build metadata); `scripts/version.sh` keeps `Cargo.lock`, the
README status line, `CHANGELOG.md` and the ramcleaner `RC_VERSION` equal to it.

**Security model.** The monitor only reads kernel interfaces and NVML and
needs no privilege for its default view. The installer refuses to build as
root, uses `sudo` only for packages, the final copy and, when needed, to give
the checkout back to its owner, never installs NVIDIA drivers or kernel
modules, and never enables the ramcleaner. The ramcleaner runs as root from
cron, defaults to preview, keeps swap recycling off unless configured, refuses
service parking and records a recovery intent before any `swapoff`.

**Tests.** Rust unit tests (`cargo test`, debug and release), `clippy` with
warnings as errors and `rustfmt`; `tests/runtime.py` against the release
binary; `tests/version.sh`; the fixture tests in `tests/shell/`. CI runs all of
them; [RELEASE.md](RELEASE.md) lists the manual hardware checks.

## Related documents

- [README](README.md): features, installation, usage, data sources, configuration.
- [SPEC](SPEC.md): engineering contract, JSON schema, layout and cost rules.
- [RELEASE](RELEASE.md) and [CHANGELOG](CHANGELOG.md): release checks and history.
- [ramcleaner README](ramcleaner/README.md): the memory-management companion.
- [Parallel build policy](../../PARALLEL_BUILDS.md): how the platform builds modules.

Copyright (c) 2026-2036 Andrea Bodei — www.andreabodei.com
