"""Exercise the dagnet independence rule through Fensu's real Python analyzer."""

import shutil
import subprocess
import sys
from pathlib import Path

import pytest

from tests.integration.scripts.fensu_policy._test_types import DagnetIndependenceTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        DagnetIndependenceTestCase(
            description="a from import of sqlbuild",
            path="src/dagnet/engine/loop.py",
            source="from sqlbuild.executor.build.models import NodeCompletion\n",
            expected_faults=1,
        ),
        DagnetIndependenceTestCase(
            description="a plain import of a sqlbuild module",
            path="src/dagnet/engine/loop.py",
            source="import sqlbuild.executor\n",
            expected_faults=1,
        ),
        DagnetIndependenceTestCase(
            description="imports within dagnet",
            path="src/dagnet/engine/loop.py",
            source="from dagnet.engine import models\nfrom . import types\nimport queue\n",
            expected_faults=0,
        ),
        DagnetIndependenceTestCase(
            description="the shared extension loader",
            path="src/dagnet/_native.py",
            source="import sqlbuild._native\n",
            expected_faults=0,
        ),
        DagnetIndependenceTestCase(
            description="sqlbuild importing dagnet",
            path="src/sqlbuild/executor/run.py",
            source="from dagnet.engine import models\nimport sqlbuild\n",
            expected_faults=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_import_when_checking_dagnet_independence_then_only_dagnet_to_sqlbuild_fails(
    tmp_path: Path,
    test_case: DagnetIndependenceTestCase,
) -> None:
    repository: Path = Path(__file__).resolve().parents[4]
    shutil.copytree(
        repository / "scripts/fensu_policy",
        tmp_path / "scripts/fensu_policy",
        ignore=shutil.ignore_patterns("__pycache__"),
    )
    (tmp_path / "scripts/__init__.py").write_text("")
    for package in ("src/dagnet", "src/sqlbuild"):
        (tmp_path / package).mkdir(parents=True, exist_ok=True)
        (tmp_path / package / "__init__.py").write_text('"""Package."""\n')
    module: Path = tmp_path / test_case.path
    module.parent.mkdir(parents=True, exist_ok=True)
    module.write_text('"""Module."""\n\n' + test_case.source)
    (tmp_path / "fensu.toml").write_text(
        '[targets.python]\nanalyzer = "python"\nroots = ["src/sqlbuild", "src/dagnet"]\n'
        'rule_modules = ["scripts.fensu_policy.rules.module_boundaries"]\n'
        'select = ["XSB085"]\n'
    )
    result: subprocess.CompletedProcess[str] = subprocess.run(
        [
            str(Path(sys.executable).with_name("fensu")),
            "check",
            "--target",
            "python",
            "--no-cache",
            "--no-color",
        ],
        cwd=tmp_path,
        capture_output=True,
        text=True,
        timeout=30,
        check=False,
    )
    assert result.returncode == int(test_case.expected_faults > 0), result.stdout + result.stderr
    assert result.stdout.count("XSB085") == test_case.expected_faults, result.stdout
