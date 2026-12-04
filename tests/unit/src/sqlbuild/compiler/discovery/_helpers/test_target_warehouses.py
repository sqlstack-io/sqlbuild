"""Loading and validation of per-target warehouse names and command-group warehouses."""

from __future__ import annotations

from pathlib import Path

import pytest

from sqlbuild._native import (
    CliUserError,
    DiscoveredProjectInputs,
    LocalTargetConfig,
    ProjectConfigError,
    TargetConfig,
    discover_project_inputs,
)
from tests.unit.src.sqlbuild.compiler.discovery._helpers._test_types import (
    TargetWarehouseNamesErrorTestCase,
    TargetWarehouseNamesTestCase,
    TargetWarehousesDiscoveryTestCase,
    UndefinedWarehouseNameTestCase,
)
from tests.unit.src.sqlbuild.compiler.discovery._helpers.helpers import (
    load_local_config,
    load_project_config,
)

_SNOWFLAKE_PROJECT: str = """
name = "shop"
adapter = "snowflake"

[connections.main]
warehouse = "ANALYTICS_WH"

[targets.dev]
connection = "main"
schema = "DEV"
""".strip()
_NAMED_GROUPS: str = (
    '\nbuild_warehouse = "large"\nquery_warehouse = "small"\n\n'
    '[targets.dev.warehouses]\nlarge = "BUILD_WH"\nsmall = "ADHOC_WH"\n'
)
_LOCAL_DUCKDB_OVERRIDE: str = (
    'adapter = "duckdb"\n\n[connections.local]\ndatabase = "dev.duckdb"\n\n'
    '[targets.dev]\nconnection = "local"\n'
)
_SNOWFLAKE_SUBCLASS_ADAPTER: str = """
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter


class SnowflakePlusAdapter(SnowflakeAdapter):
    adapter_name = "snowflake_plus"
""".lstrip()
_DUCKDB_SUBCLASS_ADAPTER: str = """
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter


class DuckDbPlusAdapter(DuckDbAdapter):
    adapter_name = "duckdb_plus"
""".lstrip()


@pytest.mark.parametrize(
    "test_case",
    [
        TargetWarehouseNamesTestCase(
            description="project target names its warehouses and points groups at them",
            contents=_SNOWFLAKE_PROJECT + _NAMED_GROUPS,
            expected_warehouses={"large": "BUILD_WH", "small": "ADHOC_WH"},
            expected_groups=("large", "small", None),
        ),
        TargetWarehouseNamesTestCase(
            description="project target names a sync warehouse for its location",
            contents=_SNOWFLAKE_PROJECT
            + '\nsync_warehouse = "tiny"\n\n[targets.dev.warehouses]\ntiny = "SYNC_WH"\n',
            expected_warehouses={"tiny": "SYNC_WH"},
            expected_groups=(None, None, "tiny"),
        ),
        TargetWarehouseNamesTestCase(
            description="target without warehouses names none",
            contents=_SNOWFLAKE_PROJECT,
            expected_warehouses={},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_project_target_warehouses_when_loading_then_names_and_groups_are_read(
    test_case: TargetWarehouseNamesTestCase, tmp_path: Path
) -> None:
    (tmp_path / "sqlbuild_project.toml").write_text(test_case.contents, encoding="utf-8")

    target: TargetConfig = load_project_config(project_dir=tmp_path).targets["dev"]

    assert dict(target.warehouses) == test_case.expected_warehouses
    assert (
        target.build_warehouse,
        target.query_warehouse,
        target.sync_warehouse,
    ) == test_case.expected_groups


@pytest.mark.parametrize(
    "test_case",
    [
        TargetWarehouseNamesTestCase(
            description="local target names a warehouse and its query group",
            contents='[targets.dev]\nquery_warehouse = "mine"\n\n[targets.dev.warehouses]\nmine = "ADHOC_WH"\n',
            expected_warehouses={"mine": "ADHOC_WH"},
            expected_groups=(None, "mine", None),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_local_target_warehouses_when_loading_then_names_and_groups_are_read(
    test_case: TargetWarehouseNamesTestCase, tmp_path: Path
) -> None:
    (tmp_path / "sqlbuild_local.toml").write_text(test_case.contents, encoding="utf-8")

    target: LocalTargetConfig = load_local_config(project_dir=tmp_path).targets["dev"]

    assert dict(target.warehouses) == test_case.expected_warehouses
    assert (
        target.build_warehouse,
        target.query_warehouse,
        target.sync_warehouse,
    ) == test_case.expected_groups


@pytest.mark.parametrize(
    "test_case",
    [
        TargetWarehouseNamesErrorTestCase(
            description="a name that is not an identifier is rejected",
            project_contents=_SNOWFLAKE_PROJECT
            + '\n\n[targets.dev.warehouses]\n"x-large" = "BIG_WH"\n',
            expected_error_fragments=('targets.dev.warehouses names "x-large"',),
        ),
        TargetWarehouseNamesErrorTestCase(
            description="a blank warehouse is rejected",
            project_contents=_SNOWFLAKE_PROJECT + '\n\n[targets.dev.warehouses]\nsmall = "  "\n',
            expected_error_fragments=(
                "targets.dev.warehouses.small must be a non-empty warehouse",
            ),
        ),
        TargetWarehouseNamesErrorTestCase(
            description="a group setting holding a template rather than a name is rejected",
            project_contents=_SNOWFLAKE_PROJECT + '\nbuild_warehouse = "${wh}"\n',
            expected_error_fragments=(
                "targets.dev.build_warehouse must name a warehouse from [targets.dev.warehouses]",
            ),
        ),
        TargetWarehouseNamesErrorTestCase(
            description="adapter without warehouses rejects project names",
            project_contents="""
name = "shop"
adapter = "duckdb"

[targets.dev]
schema = "dev"

[targets.dev.warehouses]
large = "BUILD_WH"
""".strip(),
            expected_error_fragments=(
                "[targets.dev.warehouses] sets large, but the 'duckdb' adapter "
                "has no warehouse to select",
                'sqlbuild_project.toml sets [targets.dev.warehouses] large = "BUILD_WH"',
            ),
            expected_help_fragments=(
                "remove large from [targets.dev.warehouses] in sqlbuild_project.toml",
                "need an adapter with a session warehouse",
            ),
        ),
        TargetWarehouseNamesErrorTestCase(
            description="adapter without warehouses rejects a local group setting",
            project_contents=(
                'name = "shop"\nadapter = "postgres"\n\n[targets.dev]\nschema = "dev"\n'
            ),
            local_contents='[targets.dev]\nquery_warehouse = "small"\n',
            expected_error_fragments=(
                "the 'postgres' adapter has no warehouse to select",
                'sqlbuild_local.toml sets [targets.dev] query_warehouse = "small"',
            ),
            expected_help_fragments=(
                "remove query_warehouse from [targets.dev] in sqlbuild_local.toml",
            ),
        ),
        TargetWarehouseNamesErrorTestCase(
            description="local adapter override rejects local names",
            project_contents=_SNOWFLAKE_PROJECT,
            local_contents=_LOCAL_DUCKDB_OVERRIDE
            + '\n[targets.dev.warehouses]\nmine = "ALICE_WH"\n',
            expected_error_fragments=(
                "the 'duckdb' adapter has no warehouse to select",
                'sqlbuild_local.toml sets [targets.dev.warehouses] mine = "ALICE_WH"',
            ),
            expected_help_fragments=(
                "remove mine from [targets.dev.warehouses] in sqlbuild_local.toml",
            ),
        ),
        TargetWarehouseNamesErrorTestCase(
            description="custom adapter extending duckdb rejects shared names",
            project_contents=_SNOWFLAKE_PROJECT.replace('"snowflake"', '"duckdb_plus"')
            + _NAMED_GROUPS,
            adapter_file_contents=_DUCKDB_SUBCLASS_ADAPTER,
            expected_error_fragments=("the 'duckdb_plus' adapter has no warehouse to select",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_invalid_target_warehouses_when_discovering_then_config_error_explains_fix(
    test_case: TargetWarehouseNamesErrorTestCase, tmp_path: Path
) -> None:
    (tmp_path / "sqlbuild_project.toml").write_text(test_case.project_contents, encoding="utf-8")
    (tmp_path / "sqlbuild_local.toml").write_text(test_case.local_contents, encoding="utf-8")
    (tmp_path / "python" / "adapters").mkdir(parents=True)
    (tmp_path / "python" / "adapters" / "custom.py").write_text(
        test_case.adapter_file_contents, encoding="utf-8"
    )

    with pytest.raises(ProjectConfigError) as error:
        discover_project_inputs(project_dir=tmp_path)

    assert all(fragment in str(error.value) for fragment in test_case.expected_error_fragments)
    assert all(
        fragment in (error.value.help or "") for fragment in test_case.expected_help_fragments
    )


@pytest.mark.parametrize(
    "test_case",
    [
        UndefinedWarehouseNameTestCase(
            description="a project group setting with a typo fails, listing the defined names",
            project_contents=_SNOWFLAKE_PROJECT
            + _NAMED_GROUPS.replace('build_warehouse = "large"', 'build_warehouse = "larg"'),
            local_contents="",
            expected_message=(
                "sqlbuild_project.toml [targets.dev] build_warehouse names warehouse 'larg', "
                "which target dev does not define"
            ),
            expected_help=(
                "use a name target dev defines (large, small), "
                "or add larg under [targets.dev.warehouses]"
            ),
        ),
        UndefinedWarehouseNameTestCase(
            description="a local group setting naming a warehouse the target lacks fails",
            project_contents=_SNOWFLAKE_PROJECT + _NAMED_GROUPS,
            local_contents='[targets.dev]\nquery_warehouse = "mine"\n',
            expected_message=(
                "sqlbuild_local.toml [targets.dev] query_warehouse names warehouse 'mine', "
                "which target dev does not define"
            ),
            expected_help=(
                "use a name target dev defines (large, small), "
                "or add mine under [targets.dev.warehouses]"
            ),
        ),
        UndefinedWarehouseNameTestCase(
            description="a name called build with build_warehouse unset fails rather than going unused",
            project_contents=_SNOWFLAKE_PROJECT
            + '\n[targets.dev.warehouses]\nbuild = "BUILD_WH"\n',
            local_contents="",
            expected_message="[targets.dev.warehouses] defines `build`, but `build_warehouse` is not set",
            expected_help='set `build_warehouse = "build"` on [targets.dev] to use it for builds',
        ),
        UndefinedWarehouseNameTestCase(
            description="a name called query with query_warehouse unset fails rather than going unused",
            project_contents=_SNOWFLAKE_PROJECT
            + '\n[targets.dev.warehouses]\nquery = "QUERY_WH"\n',
            local_contents="",
            expected_message="[targets.dev.warehouses] defines `query`, but `query_warehouse` is not set",
            expected_help='set `query_warehouse = "query"` on [targets.dev] to use it for queries',
        ),
        UndefinedWarehouseNameTestCase(
            description="a name called sync with sync_warehouse unset fails rather than going unused",
            project_contents=_SNOWFLAKE_PROJECT + '\n[targets.dev.warehouses]\nsync = "SYNC_WH"\n',
            local_contents="",
            expected_message="[targets.dev.warehouses] defines `sync`, but `sync_warehouse` is not set",
            expected_help='set `sync_warehouse = "sync"` on [targets.dev] to use it for location syncs',
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_group_setting_naming_an_undefined_warehouse_when_discovering_then_it_fails_c261(
    test_case: UndefinedWarehouseNameTestCase, tmp_path: Path
) -> None:
    (tmp_path / "sqlbuild_project.toml").write_text(test_case.project_contents, encoding="utf-8")
    (tmp_path / "sqlbuild_local.toml").write_text(test_case.local_contents, encoding="utf-8")

    with pytest.raises(CliUserError) as error:
        discover_project_inputs(project_dir=tmp_path)

    assert (str(error.value), error.value.code, error.value.help) == (
        test_case.expected_message,
        "C261",
        test_case.expected_help,
    )


@pytest.mark.parametrize(
    "test_case",
    [
        TargetWarehousesDiscoveryTestCase(
            description="local duckdb override leaves shared names unused",
            project_contents=_SNOWFLAKE_PROJECT + _NAMED_GROUPS,
            local_contents=_LOCAL_DUCKDB_OVERRIDE,
            expected_build="large",
        ),
        TargetWarehousesDiscoveryTestCase(
            description="custom adapter extending snowflake accepts shared names",
            project_contents=_SNOWFLAKE_PROJECT.replace('"snowflake"', '"snowflake_plus"')
            + _NAMED_GROUPS,
            adapter_file_contents=_SNOWFLAKE_SUBCLASS_ADAPTER,
            expected_build="large",
        ),
        TargetWarehousesDiscoveryTestCase(
            description="a name called build is accepted once build_warehouse names it",
            project_contents=_SNOWFLAKE_PROJECT
            + '\nbuild_warehouse = "build"\n\n[targets.dev.warehouses]\nbuild = "BUILD_WH"\n',
            expected_build="build",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_adapter_layers_when_discovering_target_warehouses_then_config_is_accepted(
    test_case: TargetWarehousesDiscoveryTestCase, tmp_path: Path
) -> None:
    (tmp_path / "sqlbuild_project.toml").write_text(test_case.project_contents, encoding="utf-8")
    (tmp_path / "sqlbuild_local.toml").write_text(test_case.local_contents, encoding="utf-8")
    (tmp_path / "python" / "adapters").mkdir(parents=True)
    (tmp_path / "python" / "adapters" / "custom.py").write_text(
        test_case.adapter_file_contents, encoding="utf-8"
    )

    discovered: DiscoveredProjectInputs = discover_project_inputs(project_dir=tmp_path)

    assert discovered.project_config.targets["dev"].build_warehouse == test_case.expected_build


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
