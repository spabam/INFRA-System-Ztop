<!-- Copyrights to Andrea Bodei 2026-2036 www.andreabodei.com -->
# Ztop metrics collection — architecture

**Folder:** `System/Ztop/src/metrics/`

**Authors:** INFRA AI OU (main author), with the help of Haxor AI OU and Yameveo.

The Rust module `metrics` of Ztop: everything the monitor measures. A
`Collector` produces one `Snapshot` per refresh (CPU, memory, temperatures,
GPUs, disks and processes), which the terminal interface draws and the JSON
modes print. GPUs are sampled on their own faster cadence and keep a short
peak history.

## Technology

- `sysinfo` 0.38 for CPU, memory, users and processes, with a minimal process
  refresh (no threads, CPU and memory only, user and command line read once
  per process).
- NVIDIA NVML through `nvml-wrapper` and, for the version-2 memory query,
  the raw bindings of `nvml-wrapper-sys`, loaded at run time; reviewed
  `unsafe` FFI with SAST suppressions.
- Linux hwmon and thermal zones for CPU temperature; `serde` for the JSON
  snapshot; `anyhow` for errors.

## Contents

| File | Role |
| --- | --- |
| `mod.rs` | `Snapshot` (JSON schema version 2: time, host name, uptime, CPU brand, physical cores, total and per-core usage, CPU temperature, RAM and swap, GPUs, disks, processes) and `Collector`: GPU sampling every 250 ms (`sample_gpu_if_due`), a grace of 8 failed polls before a GPU shows "n/a", rolling GPU peak hold, per-process GPU data merged across devices, a command-line cache keyed by PID and start time, users refreshed every 60 s. Unit tests with a fake GPU backend. |
| `cpu.rs` | Total and per-core usage, logical and physical core counts (physical read once), CPU brand. |
| `memory.rs` | Used and total RAM and swap. |
| `temp.rs` | `CpuTempReader`: hwmon sensors `coretemp`, `k10temp` or `zenpower` (preferring the package or `Tctl` label), else the `x86_pkg_temp` or first thermal zone; the path is cached and searched again when a read fails. Fixture-tree tests. |
| `gpu.rs` | `GpuBackend` trait and the NVML `GpuProbe`: per-device utilisation, temperature and VRAM (fresh, stale or unavailable), identity by UUID, per-process utilisation and VRAM unless disabled. On a driver/library version mismatch only, a private runtime `<prefix>/lib/ztop/nvml/<driver version>/libnvidia-ml.so.1` next to the installed binary. Startup diagnostics with `--verbose`; per-poll diagnostics to a file with `ZTOP_DEBUG_GPU`. On other systems the probe reports that NVML is supported on Linux only. |
| `process.rs` | `ProcRow` (PID, user, CPU %, RAM %, GPU %, VRAM, command) and sorting by CPU, RAM, GPU, VRAM or a combined total (CPU normalised by core count, VRAM as a share of total VRAM), ties broken by PID. |

## Subfolders

| Folder | Summary |
| --- | --- |
| [`disk/`](disk/ARCHITECTURE.md) | Physical disks from `/sys/block` and filesystems from `/proc/self/mountinfo`, followed through partitions, LVM, LUKS, MD RAID and btrfs; usage with `statfs`, model, kind and drive temperature; layout rescanned at most every 5 seconds. |

## How it works

The `Collector` is built from the command line (GPU, per-process GPU and
temperature switches). In interface mode `main.rs` calls `sample_gpu_if_due`
and `collect` on every tick; for `--json` and `--json-stream`, `output.rs`
builds its own collector, warms it with a first sample and collects the same
way. Without NVML or with `--no-gpu` the GPU list is empty and
the rest still works. The refresh cost budget is set in
[SPEC §11](../../SPEC.md#11-refresh-cadence-and-cost-budget).

## Related documents

- [SPEC §2 and §3](../../SPEC.md#2-gpu-behavior): GPU behaviour and data sources.
- [SPEC §7](../../SPEC.md#7-json-snapshot-contract): the JSON snapshot contract.

Copyright (c) 2026-2036 Andrea Bodei — www.andreabodei.com
