# Copyrights to Andrea Bodei 2026-2036 www.andreabodei.com
# shellcheck shell=bash
# Copyright (c) 2026 Andrea Bodei — www.andreabodei.com
# VANTAGE installer progress: one helper for every product installer.
#
# A progress bar is mandatory: every installation shows how far it is. Source
# this file and report each real stage of the work:
#
#   vantage_progress FROM TO LABEL   the work that starts now covers FROM..TO
#                                    percent of this installer's work
#   vantage_step N TOTAL LABEL       step N of TOTAL steps of about the same length
#   vantage_progress_done [LABEL]    this installer has finished
#
# Started by the platform installer ($VANTAGE_PROGRESS_FILE is set), each call
# is a line "percent<TAB>step<TAB>0-100<TAB>label" in that file and the
# platform installer draws the bar. Started on its own, the installer prints a
# progress line on standard error at every call (standard output stays for
# what scripts read from it).
#
# An installer started during a part reports inside that part: the part is
# passed on in VANTAGE_PROGRESS_BASE and VANTAGE_PROGRESS_SPAN.
#
# One installation at a time, and what is running (see the end of this file):
#
#   vantage_install_begin [--wait] [--record] MODULE...
#                                    a product installer started on its own
#                                    takes the platform's installation lock and
#                                    publishes a run record (--record: and, when
#                                    it exits with 0, records each MODULE's
#                                    installed version from its manifest);
#                                    started by the platform installer it
#                                    inherits the lock and records nothing
#   vantage_record_installed ID VERSION        records the installed version
#                                    like the platform installer (on its own only)
#   vantage_manifest_version MANIFEST ID       a module's source version, read
#                                    from its vantage-module.json as the platform does
#
# The canonical copy is System/MUUUUI/deploy/vantage-progress.sh. Each product
# keeps an identical copy in its own repository, so that it installs on its
# own; tests/test_progress_helpers.py checks that every copy matches.
_VP_BASE="${VANTAGE_PROGRESS_BASE:-0}"; _VP_SPAN="${VANTAGE_PROGRESS_SPAN:-100}"
[[ "$_VP_BASE" =~ ^[0-9]+([.][0-9]+)?$ ]] || _VP_BASE=0
[[ "$_VP_SPAN" =~ ^[0-9]+([.][0-9]+)?$ ]] || _VP_SPAN=100
# The first installer started on its own keeps the clock and the last
# percentage shown; the installers it starts continue them.
if [[ -z "${VANTAGE_PROGRESS_FILE:-}" && -z "${VANTAGE_PROGRESS_STARTED:-}" ]]; then
  VANTAGE_PROGRESS_STARTED="$(date +%s)"; export VANTAGE_PROGRESS_STARTED
fi
_vp_line() { # _vp_line PERCENT LABEL: one progress line of an installer started on its own
  local percent="$1" label="$2" filled bar now
  [[ "$percent" =~ ^[0-9]+$ ]] || return 0
  (( percent <= 100 )) || percent=100
  (( percent >= ${VANTAGE_PROGRESS_SHOWN:-0} )) || percent="${VANTAGE_PROGRESS_SHOWN:-0}"
  VANTAGE_PROGRESS_SHOWN="$percent"; export VANTAGE_PROGRESS_SHOWN
  filled=$(( percent * 24 / 100 ))
  bar="$(printf '%*s' "$filled" '' | tr ' ' '#')$(printf '%*s' "$(( 24 - filled ))" '' | tr ' ' '-')"
  now=$(( $(date +%s) - ${VANTAGE_PROGRESS_STARTED:-$(date +%s)} ))
  printf '[progress] [%s] %3d%%  %s  %dm%02ds\n' "$bar" "$percent" "$label" "$(( now / 60 ))" "$(( now % 60 ))" >&2
}
vantage_progress() { # vantage_progress FROM TO LABEL
  local at
  at="$(awk -v f="${1:-0}" -v t="${2:-100}" -v b="$_VP_BASE" -v s="$_VP_SPAN" \
    'BEGIN { printf "%.2f %.4f", b + s * f / 100, s * (t - f) / 100 }' 2>/dev/null)" || return 0
  [[ -n "$at" ]] || return 0
  export VANTAGE_PROGRESS_BASE="${at% *}" VANTAGE_PROGRESS_SPAN="${at#* }"
  if [[ -n "${VANTAGE_PROGRESS_FILE:-}" ]]; then
    [[ -w "$VANTAGE_PROGRESS_FILE" ]] || return 0
    printf 'percent\t%s\t%s\t%s\n' "${VANTAGE_PROGRESS_MODULE:-}" "${at% *}" "${3:-}" >> "$VANTAGE_PROGRESS_FILE" 2>/dev/null || true
  else
    _vp_line "${at%%.*}" "${3:-}"
    _vi_progress "${3:-}"
  fi
  return 0
}
vantage_step() { # vantage_step N TOTAL LABEL
  (( ${2:-0} > 0 )) || return 0
  vantage_progress "$(( ($1 - 1) * 100 / $2 ))" "$(( $1 * 100 / $2 ))" "${3:-} ($1/$2)"
}
vantage_progress_done() { # vantage_progress_done [LABEL]
  local end
  end="$(awk -v b="$_VP_BASE" -v s="$_VP_SPAN" 'BEGIN { printf "%.2f", b + s }' 2>/dev/null)" || return 0
  if [[ -n "${VANTAGE_PROGRESS_FILE:-}" ]]; then
    [[ -w "$VANTAGE_PROGRESS_FILE" ]] || return 0
    printf 'percent\t%s\t%s\t%s\n' "${VANTAGE_PROGRESS_MODULE:-}" "$end" "${1:-done}" >> "$VANTAGE_PROGRESS_FILE" 2>/dev/null || true
  else
    _vp_line "${end%%.*}" "${1:-done}"
    _vi_progress "${1:-done}"
  fi
  return 0
}

# --- one installation at a time, and what is running ---------------------------
# Every installation holds the platform's lock, $VANTAGE_INSTALL_LOCK (default
# /run/vantage-installer.lock, flock on an open descriptor kept for the run),
# and publishes a run record, one JSON line in $VANTAGE_INSTALL_RUNS (default
# /run/vantage/installs/<started>-<pid>.json): its origin (terminal-root: the
# platform installer from a terminal; web: the platform installer started by
# MUUUUI Admin -> Updates; terminal-module: a product installer started on its
# own), its modules, process, start, current step and percentage, log, and at
# the end its status. Admin -> Updates reads these records. A record whose
# process is gone is stale: readers ignore it, the next run removes it.
#
# The platform installer takes the lock itself and passes it on: every
# installer it starts sees VANTAGE_PROGRESS_FILE (and VANTAGE_INSTALL_LOCK_HELD)
# and inherits the lock instead of taking it again. A product installer started
# on its own takes it with vantage_install_begin; a second installation reports
# who holds the lock and stops (with --wait it waits for it).
_vi_lock() { printf '%s' "${VANTAGE_INSTALL_LOCK:-/run/vantage-installer.lock}"; }
_vi_runs() { printf '%s' "${VANTAGE_INSTALL_RUNS:-/run/vantage/installs}"; }
_vi_say() { printf '[vantage] %s\n' "$*" >&2; }
_vi_pid_start() { # _vi_pid_start PID: the process's start time (clock ticks since boot), against reused pids
  local stat="" fields
  [[ "${1:-}" =~ ^[0-9]+$ ]] || return 0
  read -r stat < "/proc/$1/stat" 2>/dev/null || return 0
  read -r -a fields <<< "${stat##*) }"
  printf '%s' "${fields[19]:-}"
}
_vi_alive() { # _vi_alive PID [START]: true while that very process runs
  [[ "${1:-}" =~ ^[0-9]+$ && -d "/proc/$1" ]] || return 1
  [[ -z "${2:-}" || "$(_vi_pid_start "$1")" == "$2" ]]
}
_vi_json() { # _vi_json TEXT: TEXT as a JSON string
  local s="${1:-}"
  s="${s//\\/\\\\}"; s="${s//\"/\\\"}"; s="${s//$'\n'/ }"; s="${s//$'\r'/ }"; s="${s//$'\t'/ }"
  if [[ "$s" == *[[:cntrl:]]* ]]; then s="$(printf '%s' "$s" | tr '[:cntrl:]' ' ')"; fi
  printf '"%s"' "$s"
}
_vi_field() { # _vi_field JSON NAME: a number or a string field of a run record
  local pattern="\"$2\"[[:space:]]*:[[:space:]]*(\"([^\"\\\\]|\\\\.)*\"|-?[0-9.]+|null)"
  [[ "$1" =~ $pattern ]] || return 0
  local value="${BASH_REMATCH[1]}"
  [[ "$value" != null ]] || return 0
  value="${value#\"}"; value="${value%\"}"
  printf '%s' "${value//\\\"/\"}"
}
# True when this process runs under an installation that holds the lock: the
# platform installer (its progress file) or an installer that took the lock.
vantage_install_inherited() {
  [[ -n "${VANTAGE_PROGRESS_FILE:-}" ]] && return 0
  local held="${VANTAGE_INSTALL_LOCK_HELD:-}" holder="" line pid stat
  local -a fields
  if [[ -n "$held" && "${held%%:*}" != "$$" ]] && _vi_alive "${held%%:*}" "${held#*:}"; then return 0; fi
  # sudo clears the environment: the holder named on the lock's first line is
  # then recognised as an ancestor of this process.
  line="$(head -n1 "$(_vi_lock)" 2>/dev/null)" || return 1
  [[ "$line" =~ ^pid\ ([0-9]+) ]] && holder="${BASH_REMATCH[1]}" || return 1
  (( holder > 1 )) || return 1   # every process descends from init
  pid="${BASHPID:-$$}"
  while [[ "$pid" =~ ^[0-9]+$ ]] && (( pid > 1 )); do
    read -r stat < "/proc/$pid/stat" 2>/dev/null || return 1
    read -r -a fields <<< "${stat##*) }"
    pid="${fields[1]:-}"
    if [[ "$pid" == "$holder" ]]; then
      command -v flock >/dev/null && ! flock -n "$(_vi_lock)" true 2>/dev/null && return 0
      return 1
    fi
  done
  return 1
}
# vantage_install_holder: who holds the lock, from its first line ("pid N,
# started ... by ...: arguments") and that process's run record.
vantage_install_holder() {
  local lock line pid file record origin modules percent step
  lock="$(_vi_lock)"
  line="$(head -n1 "$lock" 2>/dev/null)" || line=""
  pid=""; [[ "$line" =~ ^pid\ ([0-9]+) ]] && pid="${BASH_REMATCH[1]}"
  if [[ -n "$pid" ]]; then
    for file in "$(_vi_runs)"/*.json; do
      [[ -f "$file" ]] || continue
      record="$(head -c 65536 "$file" 2>/dev/null)" || continue
      [[ "$(_vi_field "$record" pid)" == "$pid" && "$(_vi_field "$record" status)" == running ]] || continue
      origin="$(_vi_field "$record" origin)"; modules="$(_vi_field "$record" modules_text)"
      percent="$(_vi_field "$record" percent)"; step="$(_vi_field "$record" step)"
      case "$origin" in
        terminal-root) origin="the platform installer in a terminal" ;;
        web) origin="MUUUUI Admin -> Updates" ;;
        terminal-module) origin="a module installer in a terminal" ;;
      esac
      line+="; ${origin:-an installation}${modules:+ of $modules}${percent:+, at ${percent}%}${step:+: $step}"
      break
    done
  fi
  printf '%s' "$line"
}
# vantage_run_open ORIGIN MODULES [LOG]: publish this process's run record.
# MODULES is a comma-separated list. Removes the stale records of others.
vantage_run_open() {
  local dir file record now pid started status ended
  dir="$(_vi_runs)"; now="$(date +%s)"
  if [[ ! -d "$dir" ]]; then
    # Only the run directory's mode is specified; parents follow the caller's umask.
    # shellcheck disable=SC2174
    mkdir -p -m 0755 "$dir" 2>/dev/null || { (( EUID == 0 )) || sudo -n install -d -m 0755 "$dir" 2>/dev/null; } || true
  fi
  for file in "$dir"/*.json; do
    [[ -f "$file" ]] || continue
    record="$(head -c 65536 "$file" 2>/dev/null)" || continue
    pid="$(_vi_field "$record" pid)"; started="$(_vi_field "$record" pid_start)"
    status="$(_vi_field "$record" status)"; ended="$(_vi_field "$record" ended)"
    if { [[ "$status" == running ]] && ! _vi_alive "$pid" "$started"; } ||
       { [[ "$ended" =~ ^[0-9]+$ ]] && (( now - ended > 86400 )); }; then
      rm -f -- "$file" 2>/dev/null || { (( EUID == 0 )) || sudo -n rm -f -- "$file" 2>/dev/null; } || true
    fi
  done
  export VANTAGE_INSTALL_RUN="$dir/$now-$$.json" VANTAGE_INSTALL_RUN_ID="$now-$$"
  export VANTAGE_INSTALL_RUN_ORIGIN="${1:-terminal-module}" VANTAGE_INSTALL_RUN_MODULES="${2:-}"
  VANTAGE_INSTALL_RUN_PID_START="$(_vi_pid_start $$)"
  export VANTAGE_INSTALL_RUN_PID="$$" VANTAGE_INSTALL_RUN_PID_START
  export VANTAGE_INSTALL_RUN_STARTED="$now" VANTAGE_INSTALL_RUN_LOG="${3:-${VANTAGE_INSTALL_RUN_LOG:-}}"
  export VANTAGE_INSTALL_RUN_USER="${SUDO_USER:-$(id -un 2>/dev/null)}"
  _VI_PERCENT=0 _VI_STEP="starting" _VI_CLOSED=0
  vantage_run_update 0 starting
}
# vantage_run_write STATUS [EXIT CODE]: write the record from the run's
# settings and the last step and percentage (running, succeeded, failed).
vantage_run_write() {
  local file="${VANTAGE_INSTALL_RUN:-}" status="${1:-running}" code=null ended=null modules="" module json tmp now
  [[ -n "$file" ]] || return 0
  now="$(date +%s)"
  [[ "${2:-}" =~ ^[0-9]+$ ]] && code="$2"
  [[ "$status" == running ]] || ended="$now"
  for module in ${VANTAGE_INSTALL_RUN_MODULES//,/ }; do modules+="${modules:+,}$(_vi_json "$module")"; done
  json="{\"format\":1,\"id\":$(_vi_json "${VANTAGE_INSTALL_RUN_ID:-}"),\"origin\":$(_vi_json "${VANTAGE_INSTALL_RUN_ORIGIN:-}")"
  json+=",\"modules\":[$modules],\"modules_text\":$(_vi_json "${VANTAGE_INSTALL_RUN_MODULES:-}")"
  json+=",\"pid\":${VANTAGE_INSTALL_RUN_PID:-0},\"pid_start\":${VANTAGE_INSTALL_RUN_PID_START:-null}"
  json+=",\"user\":$(_vi_json "${VANTAGE_INSTALL_RUN_USER:-}"),\"job\":$(_vi_json "${VANTAGE_INSTALL_JOB:-}")"
  json+=",\"log\":$(_vi_json "${VANTAGE_INSTALL_RUN_LOG:-}"),\"started\":${VANTAGE_INSTALL_RUN_STARTED:-$now},\"updated\":$now"
  json+=",\"percent\":${_VI_PERCENT:-0},\"step\":$(_vi_json "${_VI_STEP:-}"),\"status\":$(_vi_json "$status")"
  json+=",\"exit_code\":$code,\"ended\":$ended}"
  tmp="${file%/*}/.${file##*/}.$$.${RANDOM}"
  if { printf '%s\n' "$json" > "$tmp"; } 2>/dev/null; then
    chmod 0644 "$tmp" 2>/dev/null; mv -f -- "$tmp" "$file" 2>/dev/null || rm -f -- "$tmp"
  elif (( EUID != 0 )) && command -v sudo >/dev/null; then
    # An account that is not root (an interactive run that asks sudo per step).
    printf '%s\n' "$json" | sudo -n tee "$file" >/dev/null 2>&1 || true
  fi
  return 0
}
# vantage_run_update PERCENT STEP: the run is at PERCENT (0-100) and does STEP.
vantage_run_update() {
  [[ -n "${VANTAGE_INSTALL_RUN:-}" ]] || return 0
  [[ "${1:-}" =~ ^[0-9]+([.][0-9]+)?$ ]] && _VI_PERCENT="$1"
  _VI_STEP="${2:-${_VI_STEP:-}}"
  vantage_run_write running
}
# vantage_run_close EXIT_CODE: the run that this process opened has ended.
vantage_run_close() {
  # Only the process that opened it (not a subshell of it: BASHPID).
  [[ -n "${VANTAGE_INSTALL_RUN:-}" && "${VANTAGE_INSTALL_RUN_PID:-}" == "${BASHPID:-$$}" && "${_VI_CLOSED:-0}" != 1 ]] || return 0
  _VI_CLOSED=1
  local code="${1:-0}"
  [[ "$code" =~ ^[0-9]+$ ]] || code=1
  if (( code == 0 )); then _VI_PERCENT=100; vantage_run_write succeeded 0; else vantage_run_write failed "$code"; fi
  return 0
}
# A stage reported by a product installer on its own updates its run record.
_vi_progress() {
  [[ -n "${VANTAGE_INSTALL_RUN:-}" && "${VANTAGE_INSTALL_RUN_ORIGIN:-}" == terminal-module ]] || return 0
  vantage_run_update "${VANTAGE_PROGRESS_SHOWN:-0}" "${1:-}"
}
# vantage_install_begin [--wait] MODULE...: a product installer started on its
# own takes the installation lock and publishes its run record (origin
# terminal-module); under the platform installer, or under an installer that
# holds the lock, it does nothing. Returns 1 when another installation holds
# the lock (with --wait it waits). The record ends with this process's exit.
vantage_install_begin() {
  local wait=0 lock holder fd="" previous
  _VI_RECORD=0
  while [[ "${1:-}" == --wait || "${1:-}" == --record ]]; do
    [[ "$1" == --wait ]] && wait=1 || _VI_RECORD=1
    shift
  done
  vantage_install_inherited && return 0
  lock="$(_vi_lock)"
  if ! command -v flock >/dev/null; then
    _vi_say "flock is not installed: this installation cannot keep others out"
  elif [[ -w "$lock" || ( ! -e "$lock" && -w "${lock%/*}" ) ]]; then
    exec {fd}>>"$lock" || fd=""
  elif [[ -e "$lock" ]] || { (( EUID != 0 )) && sudo -n touch "$lock" 2>/dev/null; }; then
    # Another account than root locks root's file, opened for reading.
    exec {fd}<"$lock" || fd=""
  else
    _vi_say "cannot open the installation lock $lock: this installation cannot keep others out"
  fi
  if [[ -n "$fd" ]] && ! flock -n "$fd"; then
    holder="$(vantage_install_holder)"
    if (( ! wait )); then
      exec {fd}<&-
      _vi_say "another installation is running${holder:+ ($holder)}; wait for it to finish (the lock is $lock)"
      return 1
    fi
    _vi_say "another installation is running${holder:+ ($holder)}; waiting for it to finish (the lock is $lock)"
    flock "$fd" || { exec {fd}<&-; return 1; }
  fi
  _VI_LOCK_FD="$fd"
  if [[ -n "$fd" ]]; then
    local args="${0##*/} ${*:+(module ${*})}"
    { printf 'pid %s, started %s by %s: %s\n' "$$" "$(date '+%Y-%m-%d %H:%M')" "${SUDO_USER:-$(id -un)}" "$args" > "$lock"; } 2>/dev/null ||
      printf 'pid %s, started %s by %s: %s\n' "$$" "$(date '+%Y-%m-%d %H:%M')" "$(id -un)" "$args" | sudo -n tee "$lock" >/dev/null 2>&1 || true
  fi
  VANTAGE_INSTALL_LOCK_HELD="$$:$(_vi_pid_start $$)"
  export VANTAGE_INSTALL_LOCK_HELD
  vantage_run_open terminal-module "$(IFS=,; printf '%s' "$*")" "${VANTAGE_INSTALL_LOG:-}"
  _VI_MODULES="$*"
  # The main script, for vantage_find_manifest (the last entry of the call stack).
  _VI_SCRIPT="${BASH_SOURCE[${#BASH_SOURCE[@]}-1]:-$0}"
  # The record ends with this process, whatever EXIT trap the installer sets:
  # the trap set before is kept, and `trap ... EXIT` from now on sets the
  # installer's part of the one EXIT trap (see _vi_exit).
  previous="$(builtin trap -p EXIT)"; previous="${previous#trap -- }"; previous="${previous% EXIT}"
  if [[ -n "$previous" ]]; then eval "previous=$previous"; fi
  _VI_EXIT_ACTION="$previous"
  trap() { _vi_trap "$@"; }
  builtin trap _vi_exit EXIT
  return 0
}
# _vi_trap: `trap` of an installer that took the lock. Its EXIT action runs
# inside _vi_exit; every other signal and form goes to the builtin as it is.
_vi_trap() {
  local action signal
  local -a others=()
  # A subshell (`f() ( trap ... EXIT; ... )`) has EXIT traps of its own: the builtin's.
  if (( $# < 2 )) || [[ "$1" == -p || "$1" == -l || "$1" == -P || "${BASHPID:-$$}" != "${VANTAGE_INSTALL_RUN_PID:-}" ]]; then
    # Forward the caller's already-parsed trap arguments verbatim.
    # shellcheck disable=SC2064
    builtin trap "$@"; return
  fi
  if [[ "$1" == -- ]]; then shift; fi
  action="$1"; shift
  for signal in "$@"; do
    if [[ "$signal" == EXIT || "$signal" == 0 || "$signal" == SIGEXIT ]]; then
      if [[ "$action" == - ]]; then _VI_EXIT_ACTION=""; else _VI_EXIT_ACTION="$action"; fi
    else
      others+=("$signal")
    fi
  done
  (( ${#others[@]} == 0 )) || builtin trap -- "$action" "${others[@]}"
}
_vi_set_status() { return "${1:-0}"; }
# _vi_exit: the EXIT trap of an installer that took the lock: the run record
# ends with the exit status, a successful --record run records its modules'
# versions, then the installer's own EXIT action runs (with $? as it was).
_vi_exit() {
  local rc=$? module version manifest
  set +e
  if [[ "${BASHPID:-$$}" == "${VANTAGE_INSTALL_RUN_PID:-}" ]]; then
    if (( rc == 0 && ${_VI_RECORD:-0} )); then
      for module in ${_VI_MODULES:-}; do
        manifest="$(vantage_find_manifest "$module")"
        version="$(vantage_manifest_version "$manifest" "$module")"
        if [[ -n "$version" ]]; then vantage_record_installed "$module" "$version"
        else _vi_say "not recording the installed version of $module: no vantage-module.json declares its version here"; fi
      done
    fi
    vantage_run_close "$rc"
  fi
  if [[ -n "${_VI_EXIT_ACTION:-}" ]]; then _vi_set_status "$rc"; eval "$_VI_EXIT_ACTION"; fi
}
# vantage_find_manifest ID [FOLDER]: the vantage-module.json that declares
# module ID, in FOLDER (default: the folder of the installer that runs) or a
# folder above it.
vantage_find_manifest() {
  local id="${1:-}" dir="${2:-}" level
  [[ -n "$dir" ]] || dir="$(dirname -- "$(realpath -- "${_VI_SCRIPT:-$0}" 2>/dev/null || printf '%s' "${_VI_SCRIPT:-$0}")")"
  for (( level = 0; level < 8; level++ )); do
    if [[ -f "$dir/vantage-module.json" ]] && grep -Eq "\"id\"[[:space:]]*:[[:space:]]*\"$id\"" "$dir/vantage-module.json" 2>/dev/null; then
      printf '%s' "$dir/vantage-module.json"; return 0
    fi
    [[ "$dir" != / && -n "$dir" ]] || break
    dir="$(dirname -- "$dir")"
  done
  return 0
}
# vantage_install_end [EXIT_CODE]: close this installer's record now (the
# EXIT trap does it otherwise).
vantage_install_end() { vantage_run_close "${1:-0}"; }
# vantage_record_installed ID VERSION: record that module ID is installed at
# VERSION in the computer's record of installed versions, as the platform
# installer does after a module succeeds (one "id<TAB>version" line per
# module, replaced as a whole, mode 0644, under the installation lock). Under
# the platform installer it does nothing: the platform installer records it.
vantage_record_installed() {
  local id="${1:-}" version="${2:-}" state tmp rc=0
  [[ -z "${VANTAGE_PROGRESS_FILE:-}" && "${VANTAGE_INSTALL_RUN_ORIGIN:-terminal-module}" == terminal-module ]] || return 0
  [[ "$id" =~ ^[a-z][a-z0-9-]*$ && -n "$version" && "$version" != *[[:space:]]* ]] || { _vi_say "not recording the installed version of '$id': '$version' is not a version"; return 0; }
  state="${VANTAGE_INSTALLED_VERSIONS:-/var/lib/vantage/installed-versions.tsv}"
  tmp="$(mktemp)" || return 0
  { [[ -f "$state" ]] && awk -F'\t' -v id="$id" '$1!=id' "$state"; printf '%s\t%s\n' "$id" "$version"; } > "$tmp" || rc=1
  if (( rc == 0 )); then
    if [[ -w "${state%/*}" ]] || { [[ ! -e "${state%/*}" ]] && mkdir -p "${state%/*}" 2>/dev/null; }; then
      install -m 0644 -- "$tmp" "$state.new.$$" && mv -f -- "$state.new.$$" "$state" || rc=1
    elif (( EUID != 0 )); then
      sudo -n -- install -D -m 0644 -- "$tmp" "$state" 2>/dev/null || rc=1
    else
      rc=1
    fi
  fi
  rm -f -- "$tmp"
  if (( rc )); then _vi_say "could not record $id $version in $state"; else _vi_say "recorded $id $version in $state"; fi
  return 0
}
# vantage_manifest_version MANIFEST ID: the source version of module ID as the
# platform installer reads it from MANIFEST (its "version", plus "+src.<digest>"
# for a module with a "fingerprint"). Prints nothing when it cannot tell.
vantage_manifest_version() {
  [[ -f "${1:-}" && -n "${2:-}" ]] && command -v python3 >/dev/null || return 0
  python3 -I - "$1" "$2" <<'MANIFEST' 2>/dev/null || true
import hashlib, json, os, re, sys
from pathlib import Path
manifest, wanted = Path(sys.argv[1]), sys.argv[2]
def fingerprint(folder, inputs):
    files = []
    for item in inputs:
        path = folder / item
        if path.is_file():
            files.append(item)
        elif path.is_dir():
            for base, dirs, names in os.walk(path):
                dirs[:] = [d for d in dirs if d != '__pycache__']
                files += [os.path.relpath(os.path.join(base, n), folder) for n in names if not n.endswith('.pyc')]
    if not files:
        return ''
    listing = ''.join(f'{hashlib.sha256((folder / f).read_bytes()).hexdigest()}  {f}\n' for f in sorted(files, key=lambda f: f.encode()))
    return hashlib.sha256(listing.encode()).hexdigest()[:12]
for entry in json.loads(manifest.read_text()).get('modules', []):
    if entry.get('id') != wanted or not entry.get('version'):
        continue
    folder = manifest.parent / entry.get('source', '')
    spec = entry['version']
    text = (folder / spec.get('file', '')).read_text()
    if 'json' in spec:
        version = str(json.loads(text).get(spec['json']) or '')
    else:
        match = re.search(spec.get('regex', r'([0-9]+\.[0-9]+\.[0-9]+)'), text)
        version = match.group(1) if match else ''
    if version and entry.get('fingerprint'):
        digest = fingerprint(folder, entry['fingerprint'])
        version = f'{version}+src.{digest}' if digest else ''
    print(version)
MANIFEST
}
# Copyrights to Andrea Bodei 2026-2036 www.andreabodei.com
