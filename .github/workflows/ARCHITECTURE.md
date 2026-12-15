<!-- Copyrights to Andrea Bodei 2026-2036 www.andreabodei.com -->
# Ztop CI workflows — architecture

**Folder:** `System/Ztop/.github/workflows/`

**Authors:** INFRA AI OU (main author), with the help of Haxor AI OU and Yameveo.

The GitHub Actions workflow of the Ztop repository. It runs on pull requests
and on pushes to `main` or `master`.

## Technology

- GitHub Actions on `ubuntu-latest`; Rust 1.88.0 with `clippy` and `rustfmt`
  (`dtolnay/rust-toolchain`); `shellcheck`, `jq` and a Python virtual
  environment in `$HOME/.venv`.

## Contents

| File | Role |
| --- | --- |
| `ci.yml` | One `rust` job: `cargo fmt --check`, `cargo clippy --locked --all-targets -D warnings`, `cargo test --locked` in debug and release, `shellcheck` and `bash -n` of the shell scripts, `scripts/version.sh --check`, `tests/version.sh`, the `tests/shell` unittest suite, `installer.sh --check`, a release build, a JSON smoke test (`schema_version == 2`) and `tests/runtime.py` against the release binary |

Copyright (c) 2026-2036 Andrea Bodei — www.andreabodei.com
