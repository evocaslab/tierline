"""Tests for `.pre-commit-hooks.yaml`: the hook a repo adds with a repo URL and a rev, with no local hook to write."""

import re
import shutil
import subprocess
from pathlib import Path
from typing import Final

_ROOT: Final[Path] = Path(__file__).resolve().parent.parent
_MANIFEST: Final[Path] = _ROOT / ".pre-commit-hooks.yaml"


def test_manifest_names_the_tierline_hook() -> None:
    text = _MANIFEST.read_text(encoding="utf-8")
    assert "- id: tierline\n" in text
    assert "entry: tierline check\n" in text
    assert "pass_filenames: false\n" in text


def test_manifest_pins_the_released_version() -> None:
    """The hook installs the crate at the version of this tree, so a tag holds a hook that matches it."""
    cargo = (_ROOT / "Cargo.toml").read_text(encoding="utf-8")
    found = re.search(r'^\[workspace\.package\]\n(?:.*\n)*?version = "([^"]+)"', cargo, re.MULTILINE)
    assert found is not None
    assert f'"cli:evocaslab-tierline:{found.group(1)}"' in _MANIFEST.read_text(encoding="utf-8")


def test_prek_try_repo_runs_the_hook(tmp_path: Path) -> None:
    """`prek try-repo` installs the hook from this checkout and runs it: a repo with no flow config fails, by rule."""
    prek = shutil.which("prek")
    assert prek is not None
    _ = subprocess.run(["git", "init", "-q", str(tmp_path)], check=True)  # noqa: S603, S607 - fixed git argv, no shell
    result = subprocess.run(  # noqa: S603 - prek from PATH, fixed argv, no shell
        [prek, "try-repo", str(_ROOT), "tierline", "--files", "x"],
        cwd=tmp_path,
        capture_output=True,
        text=True,
        check=False,
    )
    assert "tierline" in result.stdout
    assert "dev-flow" in result.stdout
