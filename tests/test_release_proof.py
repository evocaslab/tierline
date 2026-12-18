"""Tests for `scripts/release/proof.sh`: a release needs each required condition of `tierline proof` to be `ok`."""

import json
import os
import subprocess
from pathlib import Path
from typing import Final

import pytest

_SCRIPT: Final[Path] = Path(__file__).resolve().parent.parent / "scripts" / "release" / "proof.sh"
_REQUIRED: Final[tuple[str, ...]] = ("t2", "t4", "release", "model", "deferred", "periodic")


def _stub(folder: Path, name: str, body: str) -> None:
    path = folder / name
    _ = path.write_text(f"#!/bin/sh\n{body}\n", encoding="utf-8")
    path.chmod(0o755)


def _run(tmp_path: Path, states: dict[str, str], exit_code: int = 1) -> subprocess.CompletedProcess[str]:
    """Run the script with `git`, `gh` and `cargo` replaced: `cargo` prints the conditions of `states`."""
    rows = "\n".join(json.dumps({"rule": rule, "state": state}) for rule, state in states.items())
    _ = (tmp_path / "rows").write_text(f"{rows}\n", encoding="utf-8")
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    _stub(bin_dir, "git", f'[ "$1" = rev-parse ] && echo "{tmp_path}"\nexit 0')
    _stub(bin_dir, "gh", "echo '[]'")
    _stub(bin_dir, "cargo", f'case "$*" in *"record merge"*) exit 0 ;; esac\ncat "{tmp_path}/rows"\nexit {exit_code}')
    return subprocess.run(  # noqa: S603 - the script under test, fixed argv
        [str(_SCRIPT)],
        cwd=tmp_path,
        env={**os.environ, "PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}"},
        capture_output=True,
        text=True,
        check=False,
    )


def test_passes_when_only_an_unrequired_condition_is_not_ok(tmp_path: Path) -> None:
    result = _run(tmp_path, {**dict.fromkeys(_REQUIRED, "ok"), "time": "unknown"})
    assert result.returncode == 0, result.stderr


@pytest.mark.parametrize("state", ["fail", "unknown"])
def test_refuses_a_required_condition_that_is_not_ok(tmp_path: Path, state: str) -> None:
    result = _run(tmp_path, {**dict.fromkeys(_REQUIRED, "ok"), "periodic": state})
    assert result.returncode == 1
    assert f"periodic is {state}" in result.stderr


def test_refuses_an_absent_condition(tmp_path: Path) -> None:
    result = _run(tmp_path, dict.fromkeys(_REQUIRED[:-1], "ok"))
    assert result.returncode == 1
    assert "periodic is absent" in result.stderr


def test_refuses_a_broken_run(tmp_path: Path) -> None:
    result = _run(tmp_path, dict.fromkeys(_REQUIRED, "ok"), exit_code=2)
    assert result.returncode == 2
