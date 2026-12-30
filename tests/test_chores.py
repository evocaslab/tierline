"""Tests for scripts/docs/chores.py (`just docs-chores`): which commit message lines count as a chore run."""

import subprocess
import sys
from pathlib import Path
from typing import Final

_SCRIPT: Final[Path] = Path(__file__).resolve().parent.parent / "scripts" / "docs" / "chores.py"
_TABLE: Final[str] = "| Id | Chore | When | How |\n| --- | --- | --- | --- |\n| `tidy` | Tidy up | weekly | - |\n"


def _last_run(tmp_path: Path, message: str) -> str:
    """Commit `message` in a fresh repo and return the chore's line from the script."""
    identity = ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "core.hooksPath=/dev/null"]
    for args in (["init", "-q"], ["commit", "-q", "--allow-empty", "-m", message]):
        _ = subprocess.run(["git", "-C", str(tmp_path), *identity, *args], check=True)  # noqa: S603, S607 - fixed git argv
    table = tmp_path / "CHORES.md"
    _ = table.write_text(_TABLE, encoding="utf-8")
    result = subprocess.run(  # noqa: S603 - the script under test, no shell
        [sys.executable, str(_SCRIPT), "--file", str(table), "--repo", str(tmp_path)],
        capture_output=True,
        text=True,
        check=True,
    )
    return result.stdout


def test_a_chore_line_before_another_paragraph_counts(tmp_path: Path) -> None:
    assert "never" not in _last_run(tmp_path, "tidy\n\nChore: tidy\n\nCo-Authored-By: A <a@example.com>")


def test_the_words_inside_a_sentence_do_not_count(tmp_path: Path) -> None:
    assert "never" in _last_run(tmp_path, "tidy\n\nmentions Chore: tidy inline")
