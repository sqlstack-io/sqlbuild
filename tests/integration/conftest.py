"""Shared integration fixtures."""

from __future__ import annotations

import threading
from collections.abc import Callable, Iterator
from pathlib import Path

import pytest

# The thread a held build's heartbeat writes from, every minute, until the build stops it.
_HEARTBEAT_THREAD: str = "sqlbuild-dynamic-heartbeat"


@pytest.fixture(autouse=True)
def no_heartbeat_outlives_its_test() -> Iterator[None]:
    """Fail a test that leaves a heartbeat running: it writes during later tests' builds."""

    before: frozenset[threading.Thread] = _heartbeats()
    yield
    left: frozenset[threading.Thread] = _heartbeats() - before
    assert not left, f"{len(left)} dynamic heartbeat thread(s) still running after the test"


def _heartbeats() -> frozenset[threading.Thread]:
    return frozenset(
        thread
        for thread in threading.enumerate()
        if thread.name == _HEARTBEAT_THREAD and thread.is_alive()
    )


@pytest.fixture
def write_repo_files() -> Callable[[Path, dict[str, str]], None]:
    """Write a dictionary of relative-path to content pairs into a directory."""

    def _write(repo_root: Path, repo_files: dict[str, str]) -> None:
        for relative_path, content in repo_files.items():
            file_path: Path = repo_root / relative_path
            file_path.parent.mkdir(parents=True, exist_ok=True)
            file_path.write_text(content, encoding="utf-8")

    return _write
