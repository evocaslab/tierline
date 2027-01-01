"""Tests for scripts/setup/setup-shortcuts.sh (`just setup-shortcuts`, a step of `just setup-all`)."""

import os
import subprocess
from pathlib import Path
from typing import Final

_ROOT: Final[Path] = Path(__file__).resolve().parent.parent
_SCRIPT: Final[Path] = _ROOT / "scripts" / "setup" / "setup-shortcuts.sh"


def test_the_default_command_does_not_take_the_installed_tools_name(tmp_path: Path) -> None:
    common = subprocess.run(
        ["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],  # noqa: S607 - git from PATH
        cwd=_ROOT,
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()
    _ = subprocess.run([str(_SCRIPT)], env={**os.environ, "HOME": str(tmp_path)}, check=True)  # noqa: S603 - no shell
    assert [made.name for made in (tmp_path / ".local" / "bin").iterdir()] == [f"{Path(common).parent.name}-dev"]
