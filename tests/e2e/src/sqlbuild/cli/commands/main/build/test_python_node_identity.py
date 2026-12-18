"""E2E tests for Python node version identity across decorator-input edits."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path
from textwrap import dedent

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    PythonHelperPackageIdentityE2ETestCase,
    PythonNodeIdentityBuildE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files

_LOADERS_MODULE: str = "python/nodes/loaders/orders.py"
_ASSETS_MODULE: str = "python/nodes/assets/exports.py"
_LOADERS_PATH: str = "python/nodes/loaders/orders/staged_orders/loader.py"
_ASSETS_PATH: str = "python/nodes/assets/exports/export_orders/asset.py"
_ORIGINAL_COLUMNS: str = 'LoaderColumnSpec(name="order_id", type="BIGINT")'
_ORIGINAL_RETRY: str = "RetryPolicy(max_attempts=2, retry_on=RuntimeError)"


@pytest.mark.parametrize(
    "test_case",
    [
        PythonNodeIdentityBuildE2ETestCase(
            description="loader declared column edit records a new loader version",
            edited_path=_LOADERS_PATH,
            original_text=_ORIGINAL_COLUMNS,
            edited_text=(
                'LoaderColumnSpec(name="order_id", type="BIGINT", '
                'description="Staged order identifier")'
            ),
            expected_asset_identity_status="unchanged",
            expected_loader_version_count=2,
        ),
        PythonNodeIdentityBuildE2ETestCase(
            description="asset retry constant edit changes only the asset",
            edited_path=_ASSETS_PATH,
            original_text=_ORIGINAL_RETRY,
            edited_text="RetryPolicy(max_attempts=5, retry_on=RuntimeError)",
            expected_asset_identity_status="changed",
            expected_loader_version_count=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_built_python_nodes_when_editing_decorator_inputs_then_identity_tracks_columns(
    test_case: PythonNodeIdentityBuildE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="python_node_identity_project",
        repo_files={
            "sqlbuild_project.toml": dedent(
                """
                name = "python_node_identity_project"
                adapter = "duckdb"

                [connection]
                database = "warehouse.duckdb"
                """
            ).strip()
            + "\n",
            **node_module_files(
                _LOADERS_MODULE,
                dedent(
                    f"""
                from sqlbuild.loaders import LoaderColumnSpec, loader

                STAGED_ORDER_COLUMNS = [{_ORIGINAL_COLUMNS}]


                @loader(write_strategy="replace", columns=STAGED_ORDER_COLUMNS)
                def staged_orders(ctx):
                    '''Test loader staged_orders.'''
                    return [{{"order_id": 1}}]


                @loader(write_strategy='replace', depends_on=[staged_orders])
                def raw_orders(ctx):
                    '''Test loader raw_orders.'''
                    staged = ctx.loader(staged_orders).destination
                    rows = ctx.query(f"SELECT order_id FROM {{staged}}")
                    return [{{"order_id": row[0]}} for row in rows]
                """
                ).lstrip(),
            ),
            "sql/sources/raw.yml": dedent(
                """
                sources:
                  - name: raw_orders
                    description: Test source raw_orders.
                    managed: true
                    columns:
                      - name: order_id
                        type: BIGINT
                """
            ).lstrip(),
            **node_module_files(
                _ASSETS_MODULE,
                dedent(
                    f"""
                from sqlbuild.assets import asset
                from sqlbuild.retries import RetryPolicy

                EXPORT_RETRY = {_ORIGINAL_RETRY}


                @asset(retry=EXPORT_RETRY)
                def export_orders(ctx):
                    '''Test asset export_orders.'''
                    return None
                """
                ).lstrip(),
            ),
        },
    )
    first_build: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first_build.returncode == 0, first_build.stdout + first_build.stderr

    edited: Path = project_dir / test_case.edited_path
    edited.write_text(
        edited.read_text(encoding="utf-8").replace(test_case.original_text, test_case.edited_text),
        encoding="utf-8",
    )
    plan: subprocess.CompletedProcess[str] = run_sqb(
        command=("plan", "--json"), project_dir=project_dir
    )
    second_build: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    assert plan.returncode == 0, plan.stdout + plan.stderr
    assert second_build.returncode == 0, second_build.stdout + second_build.stderr
    payload: dict[str, object] = json.loads(plan.stdout)
    statuses_by_name: dict[str, str] = {
        str(entry["name"]): str(entry["identity_status"]) for entry in payload["python_nodes"]
    }
    assert statuses_by_name["export_orders"] == test_case.expected_asset_identity_status
    assert query_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql=(
            "SELECT COUNT(DISTINCT version_hash) FROM main._sqlbuild_fingerprints "
            "WHERE node_type = 'loader' AND node_name = 'staged_orders'"
        ),
    ) == [(test_case.expected_loader_version_count,)]


@pytest.mark.parametrize(
    "test_case",
    [
        PythonHelperPackageIdentityE2ETestCase(
            description="a function body one import away changes the task",
            edited_path="python/nodes/helpers/clean.py",
            original_text="value.strip().lower()",
            edited_text="value.strip().upper()",
            expected_identity_status="changed",
            expected_version_count=2,
            expected_changed_modules=("imported module python/nodes/helpers/clean.py",),
        ),
        PythonHelperPackageIdentityE2ETestCase(
            description="a function body two imports away changes the task",
            edited_path="python/nodes/helpers/values.py",
            original_text="    return value\n",
            edited_text="    return value.upper()\n",
            expected_identity_status="changed",
            expected_version_count=2,
            expected_changed_modules=("imported module python/nodes/helpers/values.py",),
        ),
        PythonHelperPackageIdentityE2ETestCase(
            description="a module-level constant two imports away changes the task",
            edited_path="python/nodes/helpers/values.py",
            original_text='STATUS: str = "shipped"',
            edited_text='STATUS: str = "delivered"',
            expected_identity_status="changed",
            expected_version_count=2,
            expected_changed_modules=("imported module python/nodes/helpers/values.py",),
        ),
        PythonHelperPackageIdentityE2ETestCase(
            description="a module-level plain assignment two imports away changes the task",
            edited_path="python/nodes/helpers/values.py",
            original_text='PREFIX = ""',
            edited_text='PREFIX = "order:"',
            expected_identity_status="changed",
            expected_version_count=2,
            expected_changed_modules=("imported module python/nodes/helpers/values.py",),
        ),
        PythonHelperPackageIdentityE2ETestCase(
            description="a module-level dict two imports away changes the task",
            edited_path="python/nodes/helpers/values.py",
            original_text='"shipped": 1',
            edited_text='"shipped": 2',
            expected_identity_status="changed",
            expected_version_count=2,
            expected_changed_modules=("imported module python/nodes/helpers/values.py",),
        ),
        PythonHelperPackageIdentityE2ETestCase(
            description="a module-level constant one import away changes the task",
            edited_path="python/nodes/helpers/clean.py",
            original_text='SEPARATOR = ":"',
            edited_text='SEPARATOR = "|"',
            expected_identity_status="changed",
            expected_version_count=2,
            expected_changed_modules=("imported module python/nodes/helpers/clean.py",),
        ),
        PythonHelperPackageIdentityE2ETestCase(
            description="a module-level constant in the task's own file changes the task",
            edited_path="python/nodes/orders/orders/asset.py",
            original_text='RAW_STATUS = " Shipped "',
            edited_text='RAW_STATUS = " Delivered "',
            expected_identity_status="changed",
            expected_version_count=2,
            expected_changed_modules=("module python/nodes/orders/orders/asset.py",),
        ),
        PythonHelperPackageIdentityE2ETestCase(
            description="a comment-only edit keeps the task unchanged",
            edited_path="python/nodes/helpers/values.py",
            original_text='STATUS: str = "shipped"',
            edited_text='STATUS: str = "shipped"  # the current status',
            expected_identity_status="unchanged",
            expected_version_count=1,
        ),
        PythonHelperPackageIdentityE2ETestCase(
            description="a formatting-only edit keeps the task unchanged",
            edited_path="python/nodes/helpers/values.py",
            original_text='"shipped": 1',
            edited_text="'shipped' : 1",
            expected_identity_status="unchanged",
            expected_version_count=1,
        ),
        PythonHelperPackageIdentityE2ETestCase(
            description="a docstring-only edit keeps the task unchanged",
            edited_path="python/nodes/helpers/values.py",
            original_text="def suffix(value):\n",
            edited_text='def suffix(value):\n    """Return the status suffix."""\n',
            expected_identity_status="unchanged",
            expected_version_count=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_helper_package_when_editing_reached_code_then_only_behaviour_edits_change_the_task(
    test_case: PythonHelperPackageIdentityE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="python_helper_package_project",
        repo_files={
            "sqlbuild_project.toml": dedent(
                """
                name = "python_helper_package_project"
                adapter = "duckdb"

                [connection]
                database = "warehouse.duckdb"
                """
            ).strip()
            + "\n",
            "python/nodes/helpers/__init__.py": "",
            "python/nodes/helpers/values.py": dedent(
                """
                PREFIX = ""
                STATUS: str = "shipped"
                RANKS = {"shipped": 1}


                def suffix(value):
                    return value
                """
            ).lstrip(),
            **node_module_files(
                "python/nodes/helpers/clean.py",
                dedent(
                    """
                from .values import PREFIX, RANKS, STATUS, suffix

                SEPARATOR = ":"


                def normalize_status(value):
                    status = suffix(STATUS)
                    return f"{PREFIX}{value.strip().lower()}{SEPARATOR}{status}{RANKS.get(status, 0)}"
                """
                ).lstrip(),
            ),
            **node_module_files(
                "python/nodes/orders.py",
                dedent(
                    """
                import python.nodes.helpers.clean
                from sqlbuild.assets import asset

                RAW_STATUS = " Shipped "


                @asset
                def orders(ctx):
                    '''Test task orders.'''
                    return ctx.result(
                        payload={"status": python.nodes.helpers.clean.normalize_status(RAW_STATUS)}
                    )
                """
                ).lstrip(),
            ),
        },
    )
    first_build: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first_build.returncode == 0, first_build.stdout + first_build.stderr

    edited: Path = project_dir / test_case.edited_path
    edited.write_text(
        edited.read_text(encoding="utf-8").replace(test_case.original_text, test_case.edited_text),
        encoding="utf-8",
    )
    plan: subprocess.CompletedProcess[str] = run_sqb(
        command=("plan", "--json"), project_dir=project_dir
    )
    second_build: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    assert plan.returncode == 0, plan.stdout + plan.stderr
    assert second_build.returncode == 0, second_build.stdout + second_build.stderr
    payload: dict[str, object] = json.loads(plan.stdout)
    statuses_by_name: dict[str, str] = {
        str(entry["name"]): str(entry["identity_status"]) for entry in payload["python_nodes"]
    }
    assert statuses_by_name["orders"] == test_case.expected_identity_status
    changed_modules: dict[str, tuple[str, ...]] = {
        str(entry["name"]): tuple(entry.get("changed_modules", ()))
        for entry in payload["python_nodes"]
    }
    assert changed_modules["orders"] == test_case.expected_changed_modules
    assert query_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql=(
            "SELECT COUNT(DISTINCT version_hash) FROM main._sqlbuild_fingerprints "
            "WHERE node_type = 'asset' AND node_name = 'orders'"
        ),
    ) == [(test_case.expected_version_count,)]


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
