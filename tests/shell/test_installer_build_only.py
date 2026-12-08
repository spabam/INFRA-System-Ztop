# Copyrights to Andrea Bodei 2026-2036 www.andreabodei.com
"""Exercise the build/publication boundary using isolated fake Cargo artifacts."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest


INSTALLER = Path(__file__).resolve().parents[2] / "installer.sh"


class BuildOnlyTests(unittest.TestCase):
    def run_build(self, *, output=False, fail=False):
        with tempfile.TemporaryDirectory(prefix="ztop-build-only-") as directory:
            base = Path(directory)
            target = base / "target"
            target.mkdir()
            installed = base / "installed-ztop"
            installed.write_text("old monitor\n")
            env = dict(os.environ, CARGO_TARGET_DIR=str(target),
                       TEST_TARGET=str(installed), TEST_FAIL=str(int(fail)))
            env.pop("ZTOP_BUILD_OUTPUT", None)
            if output:
                env["ZTOP_BUILD_OUTPUT"] = str(base / "staging/ztop")
            result = subprocess.run(["bash", "-c", r'''
source "$1"
TARGET="$TEST_TARGET"
refuse_root_build() { :; }
ensure_rust() { :; }
ensure_build_tools() { :; }
ensure_writable_workspace() { :; }
sudo_preauth() { echo UNEXPECTED_PUBLICATION >&2; exit 91; }
check_nvidia() { echo UNEXPECTED_GPU >&2; exit 92; }
verify_ztop_gpu() { echo UNEXPECTED_GPU >&2; exit 92; }
monitor_install_needs_sudo() { echo UNEXPECTED_PUBLICATION >&2; exit 91; }
run_with_progress() {
    [[ "$TEST_FAIL" == 0 ]] || return 7
    mkdir -p "$CARGO_TARGET_DIR/release"
    printf '#!/bin/sh\necho "ztop fixture"\n' > "$CARGO_TARGET_DIR/release/ztop"
    chmod +x "$CARGO_TARGET_DIR/release/ztop"
}
install_ztop 1
''', "test", str(INSTALLER)], env=env, capture_output=True, text=True, timeout=10)
            self.assertEqual(installed.read_text(), "old monitor\n")
            self.assertNotIn("UNEXPECTED_", result.stdout + result.stderr)
            artifact = base / "staging/ztop" if output else target / "release/ztop"
            if fail:
                self.assertNotEqual(result.returncode, 0)
                self.assertFalse(artifact.exists())
                self.assertIn("release build failed", result.stderr)
            else:
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertTrue(os.access(artifact, os.X_OK))
                self.assertIn("ztop fixture", result.stdout)

    def test_build_stays_in_cargo_directory_by_default(self):
        self.run_build()

    def test_explicit_staging_destination(self):
        self.run_build(output=True)

    def test_failed_compile_cannot_publish(self):
        self.run_build(output=True, fail=True)


if __name__ == "__main__":
    unittest.main()
