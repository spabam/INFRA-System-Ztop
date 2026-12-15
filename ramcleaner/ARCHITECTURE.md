<!-- Copyrights to Andrea Bodei 2026-2036 www.andreabodei.com -->
# ztop-ramcleaner — architecture

**Folder:** `System/Ztop/ramcleaner/`

**Authors:** INFRA AI OU (main author), with the help of Haxor AI OU and Yameveo.

The optional memory-management companion of Ztop. A normal Ztop installation
does not install it; `../installer.sh --install-ramcleaner` installs the
script, its configuration, a cron schedule every 10 minutes and log rotation,
with preview mode on and swap recycling off. Its version (`RC_VERSION`) is
kept equal to the Ztop version by `../scripts/version.sh`.

## Technology

- Bash script run by root from cron; `flock` against overlapping passes.
- Linux interfaces: cgroup v2 `memory.reclaim` and `memory.current`,
  `/proc/sys/vm/compact_memory`, `/proc/pressure/memory` (PSI),
  `/proc/meminfo`, `/proc/swaps`, `swapoff`/`swapon`, `/etc/fstab`.
- Optional kernel tuning through `sysctl.d`; an example for
  `systemd-zram-generator` (zstd-compressed zram swap).

## Contents

| File | Role |
| --- | --- |
| `ztop-ramcleaner` | The companion, installed as `$PREFIX/sbin/ztop-ramcleaner`: `--status`, `--dry-run`, `--apply`, `--recover`, `--force-tier N`, `--version`. Tiers: T1 cgroup memory reclaim, T2 memory compaction, T3 recycling of one disk swap partition (off by default), T4 service parking (always refused) |
| `ramcleaner.conf` | Default configuration installed to `/etc/ztop/ramcleaner.conf` when none exists: `DRY_RUN=1`, tier switches, thresholds, cooldowns and reclaim targets |
| `cron.d.ztop-ramcleaner` | Template of `/etc/cron.d/ztop-ramcleaner`: a quiet pass every 10 minutes (the installer fills in the binary path) |
| `logrotate.ztop-ramcleaner` | Weekly rotation of `/var/log/ztop-ramcleaner.log`, four copies |
| `99-ztop-ramcleaner.sysctl.conf` | Optional `vm.*` tuning for hosts with zram, installed only by `--install-ramcleaner-tuning` and only when zram swap is active |
| `zram-generator.conf.example` | Starting point for a zram swap device; never installed |
| `README.md` | Behaviour, tradeoffs, opt-in, swap guard and recovery, outcome files |

## How it works

Each pass reads memory, swap, PSI and load, then runs the enabled tiers whose
thresholds and cooldowns allow it. A preview (`DRY_RUN=1`) only logs the
decisions. Each tier records `succeeded`, `partial`, `failed` or `skipped` in
`/var/lib/ztop-ramcleaner/state`, shown by `--status`. T3 writes a recovery
intent before `swapoff`, re-enables the device with its original options and
priority, and leaves `--recover` to finish an interrupted recovery. The file
`/run/ztop-ramcleaner.disable` suspends scheduled passes. The installer
installs each file above by name; `--uninstall-ramcleaner` removes the script,
schedule and rotation but keeps configuration, state and logs.

## Related documents

- [ramcleaner README](README.md): tiers, opt-in, safety gates and files.
- [Ztop README](../README.md#optional-ramcleaner-companion): installation commands.

Copyright (c) 2026-2036 Andrea Bodei — www.andreabodei.com
