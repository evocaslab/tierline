"""Tests for `scripts/release/notes.sh`: a release publishes its own CHANGELOG.md section."""

import os
import subprocess
from pathlib import Path
from typing import Final

import pytest

_SCRIPT: Final[Path] = Path(__file__).resolve().parent.parent / "scripts" / "release" / "notes.sh"
_REPOSITORY: Final[str] = "example/project"


def _git(folder: Path, *args: str) -> None:
    identity = ("-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false")
    _ = subprocess.run(  # noqa: S603 - fixed argv
        ["git", *identity, *args],  # noqa: S607 - git from PATH
        cwd=folder,
        check=True,
        capture_output=True,
    )


def _repository(folder: Path, changelog: str, tags: tuple[str, ...] = ("v1.1.0", "v1.2.0")) -> None:
    _git(folder, "init", "--quiet")
    _ = (folder / "CHANGELOG.md").write_text(changelog, encoding="utf-8")
    for tag in tags:
        _git(folder, "commit", "--quiet", "--allow-empty", "-m", tag)
        _git(folder, "tag", tag)


def _notes(folder: Path, tag: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(  # noqa: S603 - the script under test, fixed argv
        [str(_SCRIPT), tag],
        cwd=folder,
        env={**os.environ, "GITHUB_REPOSITORY": _REPOSITORY},
        capture_output=True,
        text=True,
        check=False,
    )


@pytest.mark.parametrize(
    "heading",
    ["## [1.2.0] - 2026-01-02", "## [1.2.0](https://example.invalid/v1.2.0)", "## 1.2.0", "## v1.2.0 - 2026-01-02"],
)
def test_prints_the_section_and_the_compare_link(tmp_path: Path, heading: str) -> None:
    body = "### Added\n\n- A [thing][ref].\n\n[ref]: https://example.invalid/thing"
    _repository(tmp_path, f"# Changelog\n\n{heading}\n\n{body}\n\n## [1.1.0]\n\n- Old.\n")
    result = _notes(tmp_path, "v1.2.0")
    assert result.returncode == 0, result.stderr
    link = f"Full Changelog: https://github.com/{_REPOSITORY}/compare/v1.1.0...v1.2.0"
    assert result.stdout == f"{body}\n\n{link}\n"


def test_the_first_release_has_no_compare_link(tmp_path: Path) -> None:
    _repository(tmp_path, "## [1.0.0]\n\n- First.\n", tags=("v1.0.0",))
    result = _notes(tmp_path, "v1.0.0")
    assert result.returncode == 0, result.stderr
    assert result.stdout == "- First.\n"


@pytest.mark.parametrize(
    "changelog",
    [
        "## [1.1.0]\n\n- Old.\n",
        "## [1.2.0]\n\n## [1.1.0]\n\n- Old.\n",
        "## [1.2.0]\n\n### Added\n\n## [1.1.0]\n\n- Old.\n",
        "## [1.2.00]\n\n- Another version.\n",
    ],
)
def test_refuses_a_missing_or_empty_section(tmp_path: Path, changelog: str) -> None:
    _repository(tmp_path, changelog)
    result = _notes(tmp_path, "v1.2.0")
    assert result.returncode == 1
    assert not result.stdout
    assert "no notes for 1.2.0" in result.stderr
