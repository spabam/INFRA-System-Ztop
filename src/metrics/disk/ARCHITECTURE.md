<!-- Copyrights to Andrea Bodei 2026-2036 www.andreabodei.com -->
# Ztop disk metrics — architecture

**Folder:** `System/Ztop/src/metrics/disk/`

**Authors:** INFRA AI OU (main author), with the help of Haxor AI OU and Yameveo.

The Rust module `metrics::disk` of Ztop: the physical disks of the computer
and how full the filesystems mounted on them are. It feeds the disk panel of
the terminal interface and the `disks` part of the JSON snapshot. Everything
comes from kernel interfaces; no `lsblk`, `df`, udev or SMART tool is run.

## Technology

- Rust standard library file access to `/sys` and `/proc/self/mountinfo`.
- `libc` for `statfs(2)` and for splitting device numbers into major and
  minor; the one `unsafe` call is reviewed and carries a SAST suppression.
- `serde` to serialise `DiskSnapshot` into the JSON output.

## Contents

| File | Role |
| --- | --- |
| `mod.rs` | `DiskSnapshot`, one record per physical disk: kernel name, model, kind (for example NVMe SSD, SATA HDD, USB disk), raw size, the number of mounted filesystems on it, their used, total and available bytes as `df` counts them, and the drive temperature. Exports the Linux `Probe`; on other systems a `Probe` that reports no disks. |
| `linux.rs` | The Linux `Probe`. Selects hardware-backed whole devices from `/sys/block` (no loop, zram, device-mapper or MD devices, optical drives, eMMC boot areas or hidden multipath paths; media must be present). Parses `/proc/self/mountinfo` and follows each filesystem's block device down to the disks: through partitions and the `slaves` of device-mapper (LVM, LUKS) and MD RAID, plus every member of a btrfs filesystem. A RAID 1 member is charged the whole filesystem; any other multi-disk filesystem is divided in proportion to size. Measures usage with `statfs`, after checking that the mount point still leads to the same device. Reads model and kind from sysfs and the temperature from the drive's own hwmon sensor (NVMe, or SATA/SAS with `drivetemp`), within a plausible range. Natural name order (`nvme2n1` before `nvme10n1`). Unit tests on synthetic sysfs trees and mount tables. |

## How it works

`Probe::sample()` runs on every refresh of the collector. The layout of disks
and mounts (and the temperatures, one reading per scan) is rescanned at most
every 5 seconds, because the mount table grows with every container on the
host; usage is measured on every sample. Drive temperatures follow the same
switch as CPU temperatures: `--no-temp`, or `show_temperatures = false` in the
configuration file, creates the probe with temperatures off.

## Related documents

- [SPEC §3, data sources](../../../SPEC.md#3-data-sources): the disk and
  temperature sources Ztop is allowed to use.
- [`metrics/`](../ARCHITECTURE.md): the collector that calls this probe.

Copyright (c) 2026-2036 Andrea Bodei — www.andreabodei.com
