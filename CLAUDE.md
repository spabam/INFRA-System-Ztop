# ZTOP — assistant instructions

- **Versioning:** use monotonically increasing `MAJOR.MINOR.PATCH` release
  numbers with UTC `+YYYYMMDD.HHMM` build metadata. Metadata identifies a
  build and does not affect ordering. Prepare a new release with
  `scripts/version.sh VERSION "change summary"`; run
  `scripts/version.sh --check` before shipping. See README §Versioning.
- **Ownership (MANDATORY):** the entire folder — every directory and file,
  including `.git/`, docs, scripts, tests and anything a session creates — must
  always be owned by `spabam:spabam`. Sessions may run as root, but the project
  belongs to user `spabam`, who runs `./installer.sh` at any moment — even
  mid-turn. Three rules:
  1. **NEVER build into the repo's `target/` as root.** Export
     `CARGO_TARGET_DIR=/root/.cache/ztop-target` before every cargo command
     so build artifacts land outside the repo.
  2. After any commit/write, run
     `chown -R spabam:spabam /home/spabam/Dropbox/Public/VANTAGE/AI/ZTOP`
     (background git operations rewrite `.git/index` as root, so do this at
     the END of the turn, not only after explicit git commands).
  3. Before ending the turn verify with
     `find /home/spabam/Dropbox/Public/VANTAGE/AI/ZTOP -not -user spabam`
     (it must print nothing). Never leave a root-owned file behind, not even
     inside `.git/`. `./installer.sh` restores ownership of the whole tree at
     the start and end of every mutating run, but that is a safety net, not a
     licence to leave root-owned files around.
- **Toolchain:** rustc is pinned to 1.88 (`rust-toolchain.toml`); `cargo` may
  need `export PATH="$HOME/.cargo/bin:$PATH"`. Keep
  `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and
  `cargo test` green — CI enforces all three. sysinfo must stay ≤ 0.38
  (0.39+ needs rustc 1.95).
- **Perf guard:** process refresh must stay minimal
  (`ProcessRefreshKind::nothing().without_tasks()` + cpu/memory/user-once/cmd-once);
  sysinfo defaults cost ~26% of a core vs ~2% (see CHANGELOG 0.4.0).
- Headless verification without a TTY:
  `$CARGO_TARGET_DIR/release/ztop --json --top 5`.

## Copyright notice

Every file of documentation and code that you create or edit carries
`Copyrights to Andrea Bodei 2026-2036 www.andreabodei.com` in the file's comment
syntax: `<!-- ... -->` on the first line of Markdown, `#` after any `#!` line,
`//` in Go, JavaScript and Rust. This is the rule of the VANTAGE workspace (the
"Mandatory copyright notice" section of the `AGENTS.md` at the top of the VANTAGE workspace),
which gives the placement for each file type and the exceptions: third-party code
and data, generated output, checksummed files and applied migrations, records and
evidence, and anything a comment would change. `COPYRIGHT` covers the files that
cannot hold a comment.

Copyright (c) 2026-2036 Andrea Bodei — www.andreabodei.com

## Mandatory SAST check

Every change to a file of code in this module (anything that runs or is
built: source, scripts, installers, tests, build and container files, executed
configuration; documentation alone is exempt) must be scanned with the VANTAGE
SAST command, and the bugs it finds fixed, before the change is complete:

```bash
sudo -u spabam sast -o /home/spabam/Dropbox/Public/VANTAGE/docs/reports/SAST/sast-report-ztop-$(date -u +%Y%m%dT%H%M%SZ) \
  /home/spabam/Dropbox/Public/VANTAGE/System/Ztop
```

- Run it as the owner of the files (`spabam`). Save the report in
  `/home/spabam/Dropbox/Public/VANTAGE/docs/reports/SAST/`, in a folder whose name starts with `sast-report-` (every engine
  skips such folders). The summary must show no *Not analysed* line, and every
  engine must complete; exit status 3 is not a pass.
- Fix every result it reports: running SAST is not enough. Every
  finding in the module, of every severity and from every engine, and not only
  in the code you changed, must be fixed in the code or, when it is not a bug,
  recorded as a reviewed false positive. An unresolved finding is an open bug
  and the change is not complete while one remains. Check each finding against the code
  first. Mark a confirmed false positive at its line with the engine's
  suppression comment and a reason (`# nosec B602 -- ...`, `nosemgrep: <rule>`,
  `gitleaks:allow`), or, where no comment is possible, in a
  `.sast-suppressions` file (`<rule> <path>[:<line>] -- <reason>`). Never edit third-party or vendored code to silence a
  finding; report it to the user instead.
- Scan again until every engine completes and the summary shows 0
  findings (reviewed false positives are listed as *Suppressed*). In the final message, say what SAST
  found, what was fixed and which findings were judged false positives.
- SAST reports are temporary: once the final scan shows 0 findings, delete
  this module's `sast-report-*` folders from `/home/spabam/Dropbox/Public/VANTAGE/docs/reports/SAST/`.

The full rule is "Mandatory SAST check of code changes" in
`/home/spabam/Dropbox/Public/VANTAGE/AGENTS.md`.
