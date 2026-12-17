"""The generated 10K-model DuckShop project the plan preview performance guard plans."""

from collections.abc import Iterator
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.plan.helpers import calibrated_duckshop_10k


@pytest.fixture(scope="module")
def duckshop_10k(tmp_path_factory: pytest.TempPathFactory) -> Iterator[tuple[Path, Path, Path]]:
    """The generated project, a planner capture of one plan of it, and the snapshot it published."""
    with calibrated_duckshop_10k(tmp_path_factory.mktemp("duckshop_10k_preview")) as calibrated:
        yield calibrated
