import shutil
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.metrics.helpers import SHOP_FIXTURE, built


@pytest.fixture(scope="module")
def shop_project(tmp_path_factory: pytest.TempPathFactory) -> Path:
    """The semantic shop fixture, built once and shared read-only."""

    project_dir: Path = tmp_path_factory.mktemp("metrics") / "semantic_shop"
    shutil.copytree(
        SHOP_FIXTURE, project_dir, ignore=shutil.ignore_patterns("storage", "target", "logs")
    )
    (project_dir / "storage").mkdir(exist_ok=True)
    built(project_dir)
    return project_dir
