<!-- Copyrights to Andrea Bodei 2026-2036 www.andreabodei.com -->
# Ztop installer and ramcleaner tests — architecture

**Folder:** `System/Ztop/tests/shell/`

**Authors:** INFRA AI OU (main author), with the help of Haxor AI OU and Yameveo.

Fixture-only Python tests of the two Bash programs of Ztop: `../../installer.sh`
and `../../ramcleaner/ztop-ramcleaner`. They source or run the scripts with
fake commands, fake `/proc` and cgroup trees and a recording `sudo`, so no test
installs packages, queries hardware, changes ownership or touches host memory
settings. CI runs them with `python -m unittest discover -s tests/shell -v`.

## Technology

- Python `unittest` with temporary directories, stub executables on `PATH`
  and fixture command output.

## Contents

| File | Role |
| --- | --- |
| `test_shell.py` | ramcleaner decisions and safety gates (preview by default, cooldowns, partial and failed outcomes, swap recycling with restored priority and recovery, suspension flag, T4 always unavailable) and installer inspection without mutations |
| `test_installer_nvidia.py` | Read-only GPU checks of the installer, NVIDIA and AMD Radeon: every GPU reported and verified, Radeon-only and mixed hosts, the sysfs card reader on a fixture tree, CPU-only hosts, failing or stale NVML and monitor output, sudo pre-authentication by install prefix |
| `test_installer_ownership.py` | Restoring ownership of the checkout to the installing user at start and exit, without recursion and without sudo when nothing is wrong |
| `test_installer_permissions.py` | Execute-permission repair of cached build scripts and the release binary, a build directory outside the checkout, refusal of symlinks and non-regular artefacts |
| `test_installer_build_only.py` | `--build-only` with fake Cargo artefacts: output stays in Cargo's directory or goes to `ZTOP_BUILD_OUTPUT`, and a failed compile publishes nothing |
| `.gitignore` | Ignores the local `__pycache__/` |

`__pycache__/` is a local Python cache, ignored by git.

Copyright (c) 2026-2036 Andrea Bodei — www.andreabodei.com
