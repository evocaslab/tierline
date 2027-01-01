"""Tests for the last line of scripts/release/release.sh (`just release-cut`)."""

import shutil
import subprocess
from pathlib import Path
from typing import Final

_SCRIPT: Final[Path] = Path(__file__).resolve().parent.parent / "scripts" / "release" / "release.sh"


def test_the_push_hint_names_only_a_command_that_exists(tmp_path: Path) -> None:
    for path, text in (("scripts/release/check.sh", "true"), ("scripts/quality/gate.sh", "true")):
        stub = tmp_path / path
        stub.parent.mkdir(parents=True, exist_ok=True)
        _ = stub.write_text(f"#!/bin/sh\n{text}\n", encoding="utf-8")
        stub.chmod(0o755)
    _ = shutil.copy2(_SCRIPT, tmp_path / "scripts" / "release" / "release.sh")
    _ = (tmp_path / "CHANGELOG.md").write_text("## [1.2.0]\n", encoding="utf-8")
    git = ["git", "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"]
    for args in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "base"]):
        _ = subprocess.run([*git, *args], cwd=tmp_path, check=True)  # noqa: S603 - fixed git argv, no shell
    done = subprocess.run(
        ["scripts/release/release.sh", "1.2.0"],  # noqa: S607 - the copy in tmp_path
        cwd=tmp_path,
        env={"PATH": "/usr/bin:/bin", "HOME": str(tmp_path), "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@t"},
        capture_output=True,
        text=True,
        check=True,
    )
    assert "git push origin main v1.2.0" in done.stdout
    assert "just release" not in done.stdout
