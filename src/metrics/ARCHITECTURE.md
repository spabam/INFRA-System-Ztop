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
- AMD Radeon through kernel files only, with the standard library: the
  card's sysfs folder and hwmon sensors, and the DRM `fdinfo` of each process.
- Linux hwmon and thermal zones for CPU temperature; `serde` for the JSON
  snapshot; `anyhow` for errors.

## Contents

| File | Role |
| --- | --- |
| `mod.rs` | `Snapshot` (JSON schema version 2: time, host name, uptime, CPU brand, physical cores, total and per-core usage, CPU temperature, RAM and swap, GPUs, disks, processes) and `Collector`: GPU sampling every 250 ms (`sample_gpu_if_due`), a grace of 8 failed polls before a GPU shows "n/a", rolling GPU peak hold, per-process GPU data merged across devices, a command-line cache keyed by PID and start time, users refreshed every 60 s. Unit tests with a fake GPU backend. |
| `cpu.rs` | Total and per-core usage, logical and physical core counts (physical read once), CPU brand. |
| `memory.rs` | Used and total RAM and swap. |
| `temp.rs` | `CpuTempReader`: hwmon sensors `coretemp`, `k10temp` or `zenpower` (preferring the package or `Tctl` label), else the `x86_pkg_temp` or first thermal zone; the path is cached and searched again when a read fails. Fixture-tree tests. |
| `gpu.rs` | `GpuBackend` trait and the NVML `GpuProbe`: per-device utilisation, temperature and VRAM (fresh, stale or unavailable), identity by UUID, per-process utilisation and VRAM unless disabled. `init_backends` probes NVIDIA and AMD independently and joins them in a composite backend (NVIDIA indices first), so a mixed host shows both and one vendor failing does not hide the other. On a driver/library version mismatch only, a private runtime `<prefix>/lib/ztop/nvml/<driver version>/libnvidia-ml.so.1` next to the installed binary. Startup diagnostics with `--verbose`; per-poll diagnostics to a file with `ZTOP_DEBUG_GPU`. On other systems the probe reports that NVML is supported on Linux only. |
| `gpu_amd.rs` | `AmdProbe`, the AMD Radeon `GpuBackend`: cards of PCI vendor `0x1002` in `/sys/class/drm` on the `amdgpu` driver (the legacy `radeon` driver gives a temperature only); utilisation from `gpu_busy_percent`, memory from `mem_info_vram_*` and `mem_info_gtt_*`, temperature and power from the card's hwmon; identity `pci-<address>`; name from libdrm's `amdgpu.ids`, the processor's model name for an integrated GPU, or `pci.ids`. An integrated GPU (the `uma` folder or the `vddnb` rail) has unified memory: its VRAM is the carve-out the firmware reserves, and the system RAM it borrows (GTT) is reported apart, never added. A runtime-suspended card is not woken. `ProcScanner` reads per-process memory and engine time from `/proc/<pid>/fdinfo` once a second and searches all processes at most every 5 seconds. Fixture-tree tests. |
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
way. Without NVML and without an AMD card, or with `--no-gpu`, the GPU list is
empty and the rest still works. The refresh cost budget is set in
[SPEC §11](../../SPEC.md#11-refresh-cadence-and-cost-budget).

## Related documents

- [SPEC §2 and §3](../../SPEC.md#2-gpu-behavior): GPU behaviour and data sources;
  [§2.4](../../SPEC.md#24-amd-radeon) for AMD Radeon and unified memory.
- [SPEC §7](../../SPEC.md#7-json-snapshot-contract): the JSON snapshot contract.

Copyright (c) 2026-2036 Andrea Bodei — www.andreabodei.com
