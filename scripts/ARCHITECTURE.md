<!-- Copyrights to Andrea Bodei 2026-2036 www.andreabodei.com -->
# Ztop scripts — architecture

**Folder:** `System/Ztop/scripts/`

**Authors:** INFRA AI OU (main author), with the help of Haxor AI OU and Yameveo.

Helper scripts of the Ztop repository: release versioning and the shared
VANTAGE installer progress helper that `../installer.sh` sources.

## Technology

- Bash with `set -euo pipefail`, `sed` and `awk`.

## Contents

| File | Role |
| --- | --- |
| `version.sh` | `scripts/version.sh VERSION "change summary"` prepares a release: checks that the new `MAJOR.MINOR.PATCH` is higher than the current one, adds UTC `+YYYYMMDD.HHMM` build metadata and writes it to `Cargo.toml`, `Cargo.lock`, the README status line, a new `CHANGELOG.md` entry and `RC_VERSION` of `ramcleaner/ztop-ramcleaner`. `--check` fails when these five places disagree or the version did not increase |
| `vantage-progress.sh` | Identical copy of the shared VANTAGE installer helper (`System/MUUUUI/deploy/vantage-progress.sh`): progress reporting to the platform installer, the installation lock `/run/vantage-installer.lock`, the run record shown in MUUUUI **Admin → Updates** and the installed-version record. The platform installer copies it into Ztop's staged build (`build_copy`) |
| `.sast-suppressions` | Reviewed SAST false positive in the shared progress helper |

## Related documents

- [Ztop README, Versioning](../README.md#versioning): version rules.
- [Version tests](../tests/ARCHITECTURE.md): `tests/version.sh` checks `version.sh` on a fixture.

Copyright (c) 2026-2036 Andrea Bodei — www.andreabodei.com
