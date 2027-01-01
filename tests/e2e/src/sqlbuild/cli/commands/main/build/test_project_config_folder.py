"""A project file split into its `config_dir` folder: the same compiled project and plan, edits in the
folder recompile, and refusals name the file and line that wrote the refused key."""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    ProjectConfigFolderE2ETestCase,
    ProjectConfigFolderEdgeCaseE2ETestCase,
    ProjectConfigFolderEditE2ETestCase,
    ProjectConfigFolderFailureE2ETestCase,
    ProjectConfigFolderRecallE2ETestCase,
    ProjectConfigFolderRuleFindingE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    compiled_sql_files,
    plan_lines,
    sqb,
)
from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import (
    build_empty_input_test_project_files,
)
from tests.e2e.src.sqlbuild.cli.commands.main.rules.helpers import write_project_files
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    prepare_inline_project,
    query_duckdb,
)

_HEAD: str = 'name = "shop"\nadapter = "duckdb"\ndefault_target = "dev"\n'
_CONNECTION: str = '\n[connection]\ndatabase = "shop.duckdb"\n'
_DEV: str = '[targets.dev]\nschema = "dev_shop"\n'
_PROD: str = '[targets.prod]\nschema = "prod_shop"\n'
_DEFAULTS: str = '[defaults]\nmaterialized = "table"\n'
_RULES: str = "[rules]\nselect = []\n"
_ONE_FILE: str = f"{_HEAD}{_CONNECTION}\n{_DEV}\n{_PROD}\n{_DEFAULTS}\n{_RULES}"
_SPLIT_HEAD: str = f'{_HEAD}config_dir = "config"\n{_CONNECTION}'
_EDGE_CASE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/project_config_folder"
_MODELS: dict[str, str] = {
    "sql/models/orders.sql": "MODEL (description 'Orders.');\n\nSELECT 1 AS id\n",
    "sql/models/order_totals.sql": (
        "MODEL (description 'Order totals.');\n\nSELECT id FROM __ref(\"orders\")\n"
    ),
}


@pytest.mark.parametrize(
    "test_case",
    [
        ProjectConfigFolderE2ETestCase(
            description="every category as a file",
            split_files={
                "sqlbuild_project.toml": _SPLIT_HEAD,
                "config/targets.toml": f"{_DEV}\n{_PROD}",
                "config/defaults.toml": _DEFAULTS,
                "config/rules.toml": _RULES,
            },
            expected_split_entries=("config", "sql", "sqlbuild_project.toml"),
        ),
        ProjectConfigFolderE2ETestCase(
            description="targets as a folder with a subfolder, rules beside the project file",
            split_files={
                "sqlbuild_project.toml": f"{_SPLIT_HEAD}\n{_RULES}",
                "config/targets/dev.toml": _DEV,
                "config/targets/live/prod.toml": _PROD,
                "config/defaults.toml": _DEFAULTS,
            },
            expected_split_entries=("config", "sql", "sqlbuild_project.toml"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_project_file_split_into_its_config_folder_when_compiling_and_planning_then_nothing_changes(
    test_case: ProjectConfigFolderE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="shop",
        repo_files={"sqlbuild_project.toml": _ONE_FILE, **_MODELS},
    )
    built: subprocess.CompletedProcess[str] = sqb(project_dir, "build")
    compiled_one_file: subprocess.CompletedProcess[str] = sqb(project_dir, "compile")
    compiled_before: dict[str, str] = compiled_sql_files(project_dir)
    planned_before: subprocess.CompletedProcess[str] = sqb(project_dir, "plan", "--target", "prod")
    planned_dev_before: subprocess.CompletedProcess[str] = sqb(project_dir, "plan")
    write_project_files(project_dir=project_dir, files=test_case.split_files)

    compiled: subprocess.CompletedProcess[str] = sqb(project_dir, "compile")
    compiled_after: dict[str, str] = compiled_sql_files(project_dir)
    planned_after: subprocess.CompletedProcess[str] = sqb(project_dir, "plan", "--target", "prod")
    planned_dev: subprocess.CompletedProcess[str] = sqb(project_dir, "plan")
    entries: tuple[str, ...] = tuple(
        sorted(
            {path.name for path in project_dir.iterdir()}
            & {"config", "sql", "sqlbuild_project.toml"}
        )
    )

    assert built.returncode == 0, built.stdout + built.stderr
    assert compiled_one_file.returncode == 0, compiled_one_file.stdout + compiled_one_file.stderr
    assert compiled.returncode == 0, compiled.stdout + compiled.stderr
    assert compiled_after == compiled_before, test_case.description
    assert planned_after.returncode == 0, planned_after.stdout + planned_after.stderr
    assert plan_lines(planned_after) == plan_lines(planned_before), test_case.description
    assert plan_lines(planned_dev) == plan_lines(planned_dev_before), test_case.description
    assert entries == test_case.expected_split_entries, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        ProjectConfigFolderEditE2ETestCase(
            description="a target's schema edited in its folder file",
            path="config/targets/dev.toml",
            edited='[targets.dev]\nschema = "dev_store"\n',
            expected_compiled_fragment="dev_store",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_split_project_when_a_folder_file_changes_then_the_next_compile_uses_it(
    test_case: ProjectConfigFolderEditE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="shop",
        repo_files={
            "sqlbuild_project.toml": f"{_SPLIT_HEAD}\n{_RULES}",
            "config/targets/dev.toml": _DEV,
            **_MODELS,
        },
    )
    first: subprocess.CompletedProcess[str] = sqb(project_dir, "build")
    write_project_files(project_dir=project_dir, files={test_case.path: test_case.edited})

    second: subprocess.CompletedProcess[str] = sqb(project_dir, "build")

    assert first.returncode == 0, first.stdout + first.stderr
    assert second.returncode == 0, second.stdout + second.stderr
    assert (
        test_case.expected_compiled_fragment
        in compiled_sql_files(project_dir)["sql/models/order_totals.sql"]
    ), test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        ProjectConfigFolderFailureE2ETestCase(
            description="the same target in two folder files",
            project_file=f"{_SPLIT_HEAD}\n{_RULES}",
            folder_files={
                "config/targets/a.toml": _DEV,
                "config/targets/b.toml": f"\n{_DEV}",
            },
            expected_message=(
                "config/targets/b.toml:2 sets targets.dev, which config/targets/a.toml:1 already "
                "sets; each setting lives in one file"
            ),
        ),
        ProjectConfigFolderFailureE2ETestCase(
            description="targets in the project file and the folder",
            project_file=f"{_SPLIT_HEAD}\n{_RULES}\n{_PROD}",
            folder_files={"config/targets/dev.toml": _DEV},
            expected_message=(
                "sqlbuild_project.toml:12 sets [targets], and config/targets/ holds targets too; "
                "set targets in one place"
            ),
        ),
        ProjectConfigFolderFailureE2ETestCase(
            description="an unknown target key in a folder file",
            project_file=f"{_SPLIT_HEAD}\n{_RULES}",
            folder_files={
                "config/targets/dev.toml": '\n[targets.dev]\nschema = "dev"\nshcema = "x"\n'
            },
            expected_message=(
                "error[D001]: config/targets/dev.toml:4 targets.dev contains unknown key(s): shcema"
            ),
        ),
        ProjectConfigFolderFailureE2ETestCase(
            description="a refused value in a folder file, named only by its key",
            project_file=f"{_SPLIT_HEAD}\n{_RULES}",
            folder_files={
                "config/targets/dev.toml": '[targets.dev]\nschema = "dev"\nplan_from = "cache"\n'
            },
            expected_message=(
                "config/targets/dev.toml:3 Expected 'plan_from' to be one of: live, synced_state"
            ),
        ),
        ProjectConfigFolderFailureE2ETestCase(
            description="a refused setting the project file keeps in a split project",
            project_file=f'{_SPLIT_HEAD}\n{_RULES}\n[git]\nbase_ref = ""\n',
            folder_files={"config/targets/dev.toml": _DEV},
            expected_message=(
                "sqlbuild_project.toml:13 git.base_ref must be a non-empty git ref such as "
                "'origin/main'"
            ),
        ),
        ProjectConfigFolderFailureE2ETestCase(
            description="an unknown target key in a project without a config folder",
            project_file=f'{_HEAD}{_CONNECTION}\n{_RULES}\n[targets.dev]\nschema = "dev"\nshcema = "x"\n',
            folder_files={},
            expected_message=(
                "sqlbuild_project.toml:13 targets.dev contains unknown key(s): shcema"
            ),
        ),
        ProjectConfigFolderFailureE2ETestCase(
            description="a rule exception without a reason in a rules folder",
            project_file=f"{_SPLIT_HEAD}\n{_DEV}",
            folder_files={
                "config/rules/main.toml": _RULES,
                "config/rules/exceptions.toml": (
                    '[[rules.rule_exceptions]]\nrule = "SQBRMODEL102"\n'
                    'path = "sql/models/orders.sql"\n'
                ),
            },
            expected_message=(
                "config/rules/exceptions.toml:1: rules.rule_exceptions.reason must be a "
                "non-empty value"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_refused_config_folder_when_compiling_then_the_error_names_the_file_and_line(
    test_case: ProjectConfigFolderFailureE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="shop",
        repo_files={
            "sqlbuild_project.toml": test_case.project_file,
            **test_case.folder_files,
            **_MODELS,
        },
    )

    compiled: subprocess.CompletedProcess[str] = sqb(project_dir, "compile")

    assert compiled.returncode != 0, test_case.description
    assert test_case.expected_message in " ".join((compiled.stdout + compiled.stderr).split()), (
        compiled.stdout + compiled.stderr
    )


@pytest.mark.parametrize(
    "test_case",
    [
        ProjectConfigFolderRuleFindingE2ETestCase(
            description="a stale allowed_tests entry in a rules folder file",
            rules_files={
                "config/rules/main.toml": (
                    '[rules]\nselect = ["SQBRTEST203"]\n\n'
                    "[rules.thresholds]\nmin_tests_per_model = 1\n"
                ),
                "config/rules/tests.toml": (
                    "# Reviewed empty-input tests.\n[rules.rule_options.SQBRTEST203]\n"
                    'allowed_tests = ["customers__reviewed_empty_input", "orders__retired_filler"]\n'
                ),
            },
            expected_finding=(
                'error[SQBRTEST203]: stale allowed_tests entry "orders__retired_filler" '
                "names no existing SQL test"
            ),
            expected_location="--> config/rules/tests.toml:2:1",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_rules_in_the_config_folder_when_an_entry_is_stale_then_the_finding_names_its_file(
    test_case: ProjectConfigFolderRuleFindingE2ETestCase, tmp_path: Path
) -> None:
    files: dict[str, str] = build_empty_input_test_project_files(
        select=("SQBRTEST203",), allowed_tests_toml="[]"
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="empty_input_orders",
        repo_files={
            **files,
            "sqlbuild_project.toml": (
                'name = "empty_input_orders"\nadapter = "duckdb"\nconfig_dir = "config"\n'
            ),
            **test_case.rules_files,
        },
    )

    compiled: subprocess.CompletedProcess[str] = sqb(project_dir, "compile")

    assert compiled.returncode == 1, compiled.stdout + compiled.stderr
    assert test_case.expected_finding in compiled.stdout, compiled.stdout + compiled.stderr
    assert test_case.expected_location in compiled.stdout, compiled.stdout + compiled.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        ProjectConfigFolderEdgeCaseE2ETestCase(
            description="targets in a subfolder, defaults in a file and rules ignores in two files",
            query="SELECT total_amount FROM dev_shop.order_totals",
            expected_rows=((25,),),
            expected_prod_schema="prod_shop",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_the_duckshop_config_folder_edge_case_when_building_then_every_category_applies(
    test_case: ProjectConfigFolderEdgeCaseE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / "project_config_folder"
    shutil.copytree(_EDGE_CASE, project_dir)

    built: subprocess.CompletedProcess[str] = sqb(project_dir, "build")
    planned: subprocess.CompletedProcess[str] = sqb(
        project_dir, "plan", "--target", "prod", "--json"
    )

    assert built.returncode == 0, built.stdout + built.stderr
    assert (
        tuple(query_duckdb(db_path=project_dir / "shop.duckdb", sql=test_case.query))
        == test_case.expected_rows
    ), built.stdout
    assert planned.returncode == 0, planned.stdout + planned.stderr
    assert test_case.expected_prod_schema in planned.stdout, planned.stdout


@pytest.mark.parametrize(
    "test_case",
    [
        ProjectConfigFolderRecallE2ETestCase(
            description="the Recall connection in a connections folder file",
            connections_file='[connections.history]\nadapter = "sqlite"\npath = "logs/history.sqlite3"\n',
            expected_store="logs/history.sqlite3",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_recall_connection_in_the_config_folder_when_building_then_recall_writes_to_it(
    test_case: ProjectConfigFolderRecallE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="shop",
        repo_files={
            "sqlbuild_project.toml": (
                f"{_SPLIT_HEAD}\n{_DEV}\n{_RULES}\n"
                '[recall]\nwrite_connection = "history"\nread_connection = "history"\n'
            ),
            "config/connections.toml": test_case.connections_file,
            **_MODELS,
        },
    )

    built: subprocess.CompletedProcess[str] = sqb(project_dir, "build")

    assert built.returncode == 0, built.stdout + built.stderr
    assert (project_dir / test_case.expected_store).is_file(), built.stdout + built.stderr
    assert not (project_dir / "logs/recall.sqlite3").exists(), test_case.description
