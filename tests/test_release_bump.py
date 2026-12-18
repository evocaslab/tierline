"""Tests for `scripts/release/bump.sh`: the version bump follows SemVer against the last tag."""

import shutil
import subprocess
from pathlib import Path
from typing import Final

import pytest

_ROOT: Final[Path] = Path(__file__).resolve().parent.parent
_SCRIPT: Final[Path] = _ROOT / "scripts" / "release" / "bump.sh"
_GOLDEN: Final[str] = "crates/tierline/tests/golden/cli-surface.txt"


def _git(repo: Path, *args: str) -> None:
    _ = subprocess.run(  # noqa: S603 - fixed git argv, no shell
        ["git", "-c", "user.email=t@example.org", "-c", "user.name=t", *args],  # noqa: S607 - git from PATH
        cwd=repo,
        check=True,
        capture_output=True,
    )


def _write(repo: Path, version: str, changelog: str, golden: str = "a\nb\n") -> None:
    _ = (repo / "Cargo.toml").write_text(f'[workspace.package]\nversion = "{version}"\n', encoding="utf-8")
    _ = (repo / "CHANGELOG.md").write_text(changelog, encoding="utf-8")
    _ = (repo / _GOLDEN).write_text(golden, encoding="utf-8")


@pytest.fixture
def repo(tmp_path: Path) -> Path:
    """A repo tagged v0.3.0 with the script copied in; the tests then edit the version."""
    script = tmp_path / "scripts" / "release" / "bump.sh"
    script.parent.mkdir(parents=True)
    _ = shutil.copy(_SCRIPT, script)
    (tmp_path / _GOLDEN).parent.mkdir(parents=True)
    _git(tmp_path, "init", "-q", "-b", "main")
    _write(tmp_path, "0.3.0", "# Changelog\n\n## [0.3.0] - 2026-12-13\n\n- first\n")
    _git(tmp_path, "add", "-A")
    _git(tmp_path, "commit", "-q", "-m", "release")
    _git(tmp_path, "tag", "v0.3.0")
    return tmp_path


def _run(repo: Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(  # noqa: S603 - the copied script, fixed argv, no shell
        ["bash", str(repo / "scripts" / "release" / "bump.sh"), *args],  # noqa: S607 - bash from PATH
        cwd=repo,
        capture_output=True,
        text=True,
        check=False,
    )


def _section(version: str, body: str) -> str:
    return f"# Changelog\n\n## [{version}] - 2026-12-14\n\n{body}\n\n## [0.3.0] - 2026-12-13\n\n- first\n"


def test_no_bump_passes_in_the_gate_and_fails_for_a_tag(repo: Path) -> None:
    assert _run(repo).returncode == 0
    _git(repo, "tag", "v0.4.0")
    done = _run(repo, "v0.3.0")
    assert done.returncode == 1
    assert "below the last tag v0.4.0" in done.stderr


def test_patch_bump_needs_a_changelog_section(repo: Path) -> None:
    _write(repo, "0.3.1", "# Changelog\n\n## [0.3.0] - 2026-12-13\n\n- first\n")
    done = _run(repo)
    assert done.returncode == 1
    assert "no ## [0.3.1] section" in done.stderr


def test_patch_bump_with_a_section_passes(repo: Path) -> None:
    _write(repo, "0.3.1", _section("0.3.1", "### Fixed\n\n- a fix"))
    done = _run(repo, "v0.3.1")
    assert done.returncode == 0, done.stderr
    assert "patch bump" in done.stdout


def test_a_lower_version_fails(repo: Path) -> None:
    _write(repo, "0.2.9", _section("0.2.9", "- x"))
    done = _run(repo)
    assert done.returncode == 1
    assert "below the last tag" in done.stderr


def test_minor_bump_before_1_0_needs_a_breaking_line(repo: Path) -> None:
    _write(repo, "0.4.0", _section("0.4.0", "### Added\n\n- a feature"))
    done = _run(repo)
    assert done.returncode == 1
    assert "Breaking:" in done.stderr
    _write(repo, "0.4.0", _section("0.4.0", "Breaking: a limit counts differently.\n\n### Changed\n\n- a limit"))
    assert _run(repo, "v0.4.0").returncode == 0


def test_patch_bump_with_a_breaking_line_fails(repo: Path) -> None:
    _write(repo, "0.3.1", _section("0.3.1", "Breaking: a flag is gone."))
    done = _run(repo)
    assert done.returncode == 1
    assert "says 'Breaking:'" in done.stderr


def test_removed_golden_line_under_a_patch_bump_fails(repo: Path) -> None:
    _write(repo, "0.3.1", _section("0.3.1", "### Fixed\n\n- a fix"), golden="a\n")
    done = _run(repo)
    assert done.returncode == 1
    assert "removed from" in done.stderr


def test_added_golden_line_under_a_patch_bump_passes(repo: Path) -> None:
    _write(repo, "0.3.1", _section("0.3.1", "### Added\n\n- a flag"), golden="a\nb\nc\n")
    assert _run(repo).returncode == 0


def test_previous_names_the_baseline_tag(repo: Path) -> None:
    _write(repo, "0.3.1", _section("0.3.1", "- x"))
    _git(repo, "tag", "v0.3.1")
    done = _run(repo, "--previous", "v0.3.1")
    assert done.stdout.strip() == "v0.3.0"
