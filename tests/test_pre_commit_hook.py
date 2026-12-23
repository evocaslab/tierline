"""Tests for `.pre-commit-hooks.yaml`: the hook a repo adds with a repo URL and a rev, with no local hook to write."""

import os
import shutil
import subprocess
from pathlib import Path
from typing import Final

_ROOT: Final[Path] = Path(__file__).resolve().parent.parent
_MANIFEST: Final[Path] = _ROOT / ".pre-commit-hooks.yaml"
# prek builds the hook with `cargo install`, the release profile. The test asks whether it installs and runs, not how
# fast it runs: without optimisation and LTO the build takes a quarter of the time.
_CHEAP_BUILD: Final[dict[str, str]] = {
    "CARGO_PROFILE_RELEASE_OPT_LEVEL": "0",
    "CARGO_PROFILE_RELEASE_LTO": "off",
    "CARGO_PROFILE_RELEASE_CODEGEN_UNITS": "256",
}


def test_manifest_names_the_tierline_hook() -> None:
    text = _MANIFEST.read_text(encoding="utf-8")
    assert "- id: tierline\n" in text
    assert "entry: tierline check\n" in text
    assert "pass_filenames: false\n" in text


def test_manifest_installs_the_checked_out_rev() -> None:
    """The hook is built from the `rev` a repo names: it pins no version of itself, published or not."""
    text = _MANIFEST.read_text(encoding="utf-8")
    assert "language: rust\n" in text
    assert "\n  additional_dependencies:" not in text


def test_prek_try_repo_runs_the_hook(tmp_path: Path) -> None:
    """`prek try-repo` installs the hook from this checkout and runs it: a repo with no flow config fails, by rule."""
    prek = shutil.which("prek")
    assert prek is not None
    _ = subprocess.run(["git", "init", "-q", str(tmp_path)], check=True)  # noqa: S603, S607 - fixed git argv, no shell
    result = subprocess.run(  # noqa: S603 - prek from PATH, fixed argv, no shell
        [prek, "try-repo", str(_ROOT), "tierline", "--files", "x"],
        cwd=tmp_path,
        env={**os.environ, **_CHEAP_BUILD},
        capture_output=True,
        text=True,
        check=False,
    )
    assert "tierline" in result.stdout
    assert "dev-flow" in result.stdout
