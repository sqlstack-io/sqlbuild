"""Jobs select their nodes on the command line like any other resource, loading only when named."""

from __future__ import annotations

from pathlib import Path

import duckdb
import pytest

from sqlbuild._native import run_cli as main
from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    InvalidWorkJobTestCase,
    JobSelectorBuildTestCase,
    LocalGroupSettingsTestCase,
)

_MODEL_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "demo"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
        '[connection]\ndatabase = "demo.duckdb"\n\n[targets.dev]\n\n[targets.prod]\n'
    ),
    "sql/models/stg_orders.sql": (
        "MODEL (description 'Staged orders.', materialized table, tags [staging]);\n"
        "SELECT 1 AS order_id\n"
    ),
    "sql/models/orders.sql": (
        "MODEL (description 'Orders.', materialized table, tags [finance]);\n"
        'SELECT order_id FROM __ref("stg_orders")\n'
    ),
    "sql/models/customers.sql": (
        "MODEL (description 'Customers.', materialized table);\nSELECT 7 AS customer_id\n"
    ),
}
_OFF_TARGET_FIXTURE: Path = Path("benchmarks/duckshop/edge_cases/orchestration/off_target_members")
_CLONE_JANITOR_FIXTURE: Path = Path(
    "benchmarks/duckshop/edge_cases/orchestration/clone_janitor_jobs"
)

_MEMBER_FAILURES_FIXTURE: Path = Path(
    "benchmarks/duckshop/edge_cases/orchestration/local_member_failures"
)
_STOCK_MODEL_FILES: dict[str, str] = {
    "sqlbuild_project.toml": _MODEL_FILES["sqlbuild_project.toml"],
    "sql/models/stock_counts.sql": (
        "MODEL (description 'Stock counts.', materialized table);\nSELECT 3 AS units\n"
    ),
    "sql/models/price_feed.sql": (
        "MODEL (description 'A price feed that fails.', materialized table);\n"
        "SELECT error('price feed is down') AS price\n"
    ),
    "sql/models/stock_report.sql": (
        "MODEL (description 'Stock report.', materialized table);\n"
        'SELECT units FROM __ref("stock_counts")\n'
    ),
    "sql/models/price_report.sql": (
        "MODEL (description 'Price report.', materialized table);\n"
        'SELECT price FROM __ref("price_feed")\n'
    ),
    "sql/models/stock_export.sql": (
        "MODEL (description 'Stock export.', materialized table);\n"
        'SELECT units FROM __ref("stock_counts")\n'
    ),
}


_MEMBER_SETTINGS_FIXTURE: Path = Path(
    "benchmarks/duckshop/edge_cases/orchestration/local_member_settings"
)
_REGIONAL_STOCK_FILES: dict[str, str] = {
    "sqlbuild_project.toml": _MODEL_FILES["sqlbuild_project.toml"],
    **{
        f"sql/models/{region}_stock.sql": (
            "MODEL (description 'Stock by region.', materialized table, "
            "columns (region (audits [accepted_values (values ['west'], severity warn)])));\n"
            f"SELECT '{region}' AS region\n"
        )
        for region in ("north", "south")
    },
}
_PROJECT_FILES: dict[str, str] = {
    **_MODEL_FILES,
    "orchestration/jobs/nightly_job.toml": (
        'name = "nightly_job"\ndescription = "Orders."\nselect = "+orders"\n'
    ),
    "orchestration/jobs/crm_job.toml": (
        'name = "crm_job"\ndescription = "Customers."\nselect = "customers"\n'
    ),
    "orchestration/jobs/restock_job.toml": (
        'name = "restock_job"\n'
        'description = "Prod only."\n'
        'select = "customers"\n'
        'targets = ["prod"]\n'
    ),
    "orchestration/jobs/sales/staging_job.toml": (
        'name = "staging_job"\ndescription = "Staged orders."\nselect = "stg_orders"\n'
    ),
    "orchestration/jobs/sales/accounts/accounts_job.toml": (
        'name = "accounts_job"\ndescription = "Customers."\nselect = "customers"\n'
    ),
    "orchestration/jobs/sales/accounts/orders_copy_job.toml": (
        'name = "orders_copy_job"\ndescription = "Orders."\nselect = "orders"\n'
        'clone = { from = "prod" }\n'
    ),
    **{
        f"orchestration/{path.relative_to(_CLONE_JANITOR_FIXTURE).as_posix()}": path.read_text()
        for path in sorted(_CLONE_JANITOR_FIXTURE.rglob("*.toml"))
    },
    "orchestration/job_groups/daily_job_group.toml": (
        'name = "daily_job_group"\ndescription = "Everything."\njobs = ["nightly_job", "crm_job"]\n'
    ),
    "orchestration/sensors/overdue_sensor.py": (
        "from pathlib import Path\n"
        "from sqlbuild.orchestration import PlatformEventKind, RunRequest, platform_event, sensor\n"
        "Path(__file__).parents[2].joinpath('sensor_imported').write_text('yes')\n"
        "@sensor(description='Catch up.', when=platform_event(kinds=[PlatformEventKind.TICK_OVERDUE]))\n"
        "def overdue_sensor(ctx):\n    return RunRequest(job='nightly_job')\n"
    ),
}


@pytest.mark.parametrize(
    "test_case",
    [
        JobSelectorBuildTestCase(
            description="a job prefix builds the job's nodes",
            build_args=("--select", "job:nightly_job"),
            expected_exit_code=0,
            expected_tables=frozenset({"orders", "stg_orders"}),
        ),
        JobSelectorBuildTestCase(
            description="a bare job name needs no prefix",
            build_args=("--select", "nightly_job"),
            expected_exit_code=0,
            expected_tables=frozenset({"orders", "stg_orders"}),
        ),
        JobSelectorBuildTestCase(
            description="a job group builds its jobs' nodes",
            build_args=("--select", "job_group:daily_job_group"),
            expected_exit_code=0,
            expected_tables=frozenset({"customers", "orders", "stg_orders"}),
        ),
        JobSelectorBuildTestCase(
            description="a bare job group name needs no prefix",
            build_args=("--select", "daily_job_group"),
            expected_exit_code=0,
            expected_tables=frozenset({"customers", "orders", "stg_orders"}),
        ),
        JobSelectorBuildTestCase(
            description="a job prefix naming a job group names the job group prefix",
            build_args=("--select", "job:daily_job_group"),
            expected_exit_code=1,
            expected_tables=frozenset(),
            expected_fragment=(
                "'job:daily_job_group' names a job group, and job: selects jobs only"
                "\n  = help: select it with 'job_group:daily_job_group'"
            ),
        ),
        JobSelectorBuildTestCase(
            description="a job group prefix naming a job names the job prefix",
            build_args=("--select", "job_group:nightly_job"),
            expected_exit_code=1,
            expected_tables=frozenset(),
            expected_fragment=(
                "'job_group:nightly_job' names a job, and job_group: selects job groups only"
                "\n  = help: select it with 'job:nightly_job'"
            ),
        ),
        JobSelectorBuildTestCase(
            description="a job pattern matches jobs only",
            build_args=("--select", "job:*ly_job*"),
            expected_exit_code=0,
            expected_tables=frozenset({"orders", "stg_orders"}),
        ),
        JobSelectorBuildTestCase(
            description="a job group intersects with a tag",
            build_args=("--select", "job_group:daily_job_group,tag:staging"),
            expected_exit_code=0,
            expected_tables=frozenset({"stg_orders"}),
        ),
        JobSelectorBuildTestCase(
            description="a job can be excluded from a job group",
            build_args=("--select", "job_group:daily_job_group", "--exclude", "job:crm_job"),
            expected_exit_code=0,
            expected_tables=frozenset({"orders", "stg_orders"}),
        ),
        JobSelectorBuildTestCase(
            description="a job declared for another target is not selectable",
            build_args=("--select", "job:restock_job"),
            expected_exit_code=1,
            expected_tables=frozenset(),
            expected_fragment="unknown job name 'restock_job'",
        ),
        JobSelectorBuildTestCase(
            description="a job declared for the selected target is selectable",
            build_args=("--target", "prod", "--select", "job:restock_job"),
            expected_exit_code=0,
            expected_tables=frozenset({"customers"}),
        ),
        JobSelectorBuildTestCase(
            description="a clone job is refused and names the sqb clone that runs it",
            build_args=("--select", "job:refresh_customers_job"),
            expected_exit_code=1,
            expected_tables=frozenset(),
            expected_fragment=(
                "job 'refresh_customers_job' is a clone job, which copies its nodes from 'prod' "
                "instead of building them; run it with "
                "`sqb clone --from prod --to dev --select job:refresh_customers_job`"
            ),
        ),
        JobSelectorBuildTestCase(
            description="a janitor job selects no nodes and names the command that runs it",
            build_args=("--select", "cleanup_job"),
            expected_exit_code=1,
            expected_tables=frozenset(),
            expected_fragment=(
                "job 'cleanup_job' selects no nodes: it is a janitor job, which cleans up its "
                "whole target; run it with `sqb janitor --job cleanup_job`"
            ),
        ),
        JobSelectorBuildTestCase(
            description="model selectors build without job declarations",
            build_args=("--select", "+orders"),
            expected_exit_code=0,
            expected_tables=frozenset({"orders", "stg_orders"}),
        ),
        JobSelectorBuildTestCase(
            description="a job folder builds what the jobs in it and its subfolders select",
            build_args=("--select", "jobpath:sales"),
            expected_exit_code=0,
            expected_tables=frozenset({"stg_orders", "customers"}),
        ),
        JobSelectorBuildTestCase(
            description="a job subfolder builds only what its own build jobs select",
            build_args=("--select", "jobpath:sales/accounts/"),
            expected_exit_code=0,
            expected_tables=frozenset({"customers"}),
        ),
        JobSelectorBuildTestCase(
            description="a job folder with no jobs names the closest folder",
            build_args=("--select", "jobpath:sale"),
            expected_exit_code=1,
            expected_tables=frozenset(),
            expected_fragment=(
                "no jobs declared under 'orchestration/jobs/sale'\n  = help: did you mean 'sales'?"
            ),
        ),
        JobSelectorBuildTestCase(
            description="an unknown job suggests a known one",
            build_args=("--select", "job:nightyl"),
            expected_exit_code=1,
            expected_tables=frozenset(),
            expected_fragment="unknown job name 'nightyl'",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_declared_jobs_when_building_by_job_then_only_their_nodes_build(
    test_case: JobSelectorBuildTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    for relative_path, contents in _PROJECT_FILES.items():
        destination: Path = tmp_path / relative_path
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(contents, encoding="utf-8")

    exit_code: int = main(
        ["--project-dir", str(tmp_path), "--no-color", "build", "--no-tests", *test_case.build_args]
    )
    captured: str = "".join(capsys.readouterr())

    assert exit_code == test_case.expected_exit_code, captured
    assert test_case.expected_fragment in captured
    assert not (tmp_path / "sensor_imported").exists()
    with duckdb.connect(str(tmp_path / "demo.duckdb")) as warehouse:
        rows: list[tuple[str]] = warehouse.sql(
            "SELECT table_name FROM duckdb_tables() "
            "WHERE NOT internal AND NOT starts_with(table_name, '_sqlbuild')"
        ).fetchall()
    assert {name for (name,) in rows} == test_case.expected_tables


@pytest.mark.parametrize(
    "test_case",
    [
        JobSelectorBuildTestCase(
            description="a failed node skips only what reads it in a partial member, and all of a skip member",
            build_args=("--select", "job_group:stock_job_group"),
            expected_exit_code=1,
            expected_tables=frozenset({"stock_counts", "stock_report"}),
        ),
        JobSelectorBuildTestCase(
            description="without job settings, members still build apart and in order",
            build_args=("--no-job-settings", "--select", "job_group:stock_job_group"),
            expected_exit_code=1,
            expected_tables=frozenset({"stock_counts", "stock_report"}),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_member_fails_when_building_its_group_locally_then_later_members_follow_on_failure(
    test_case: JobSelectorBuildTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    files: dict[str, str] = {
        **_STOCK_MODEL_FILES,
        **{
            f"orchestration/{path.relative_to(_MEMBER_FAILURES_FIXTURE).as_posix()}": path.read_text()
            for path in sorted(_MEMBER_FAILURES_FIXTURE.rglob("*.toml"))
        },
    }
    for relative_path, contents in files.items():
        destination: Path = tmp_path / relative_path
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(contents, encoding="utf-8")

    exit_code: int = main(
        ["--project-dir", str(tmp_path), "--no-color", "build", "--no-tests", *test_case.build_args]
    )
    captured: str = "".join(capsys.readouterr())

    assert exit_code == test_case.expected_exit_code, captured
    with duckdb.connect(str(tmp_path / "demo.duckdb")) as warehouse:
        rows: list[tuple[str]] = warehouse.sql(
            "SELECT table_name FROM duckdb_tables() "
            "WHERE NOT internal AND NOT starts_with(table_name, '_sqlbuild') "
            "AND NOT ends_with(table_name, '__staging')"
        ).fetchall()
    assert {name for (name,) in rows} == test_case.expected_tables, captured


@pytest.mark.parametrize(
    "test_case",
    [
        LocalGroupSettingsTestCase(
            description="each member builds with its own settings, and a member that only warns passes",
            build_args=("--select", "job_group:regional_stock_job_group"),
            expected_exit_code=0,
            expected_warned_builds=1,
        ),
        LocalGroupSettingsTestCase(
            description="without job settings, every member runs its audits",
            build_args=("--no-job-settings", "--select", "job_group:regional_stock_job_group"),
            expected_exit_code=0,
            expected_warned_builds=2,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_members_with_their_own_settings_when_building_their_group_locally_then_each_uses_its_own(
    test_case: LocalGroupSettingsTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    files: dict[str, str] = {
        **_REGIONAL_STOCK_FILES,
        **{
            f"orchestration/{path.relative_to(_MEMBER_SETTINGS_FIXTURE).as_posix()}": path.read_text()
            for path in sorted(_MEMBER_SETTINGS_FIXTURE.rglob("*.toml"))
        },
    }
    for relative_path, contents in files.items():
        destination: Path = tmp_path / relative_path
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(contents, encoding="utf-8")

    exit_code: int = main(
        ["--project-dir", str(tmp_path), "--no-color", "build", "--no-tests", *test_case.build_args]
    )
    captured: str = "".join(capsys.readouterr())

    assert exit_code == test_case.expected_exit_code, captured
    assert captured.count("Completed with warnings") == test_case.expected_warned_builds, captured
    assert "Job group regional_stock_job_group: warn" in captured


@pytest.mark.parametrize(
    "test_case",
    [
        JobSelectorBuildTestCase(
            description="a group skips a member declared only for another target",
            build_args=("--select", "job_group:daily_job_group"),
            expected_exit_code=0,
            expected_tables=frozenset({"orders", "stg_orders"}),
        ),
        JobSelectorBuildTestCase(
            description="a group runs that member under the target it is declared for",
            build_args=("--target", "prod", "--select", "job_group:daily_job_group"),
            expected_exit_code=0,
            expected_tables=frozenset({"customers", "orders", "stg_orders"}),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_group_member_declared_for_another_target_when_building_the_group_then_it_is_skipped(
    test_case: JobSelectorBuildTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    files: dict[str, str] = {
        **_MODEL_FILES,
        **{
            f"orchestration/{path.relative_to(_OFF_TARGET_FIXTURE).as_posix()}": path.read_text()
            for path in sorted(_OFF_TARGET_FIXTURE.rglob("*.toml"))
        },
    }
    for relative_path, contents in files.items():
        destination: Path = tmp_path / relative_path
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(contents, encoding="utf-8")

    exit_code: int = main(
        [
            "--project-dir",
            str(tmp_path),
            "--no-color",
            "build",
            "--no-tests",
            *test_case.build_args,
        ]
    )
    captured: str = "".join(capsys.readouterr())

    assert exit_code == test_case.expected_exit_code, f"{test_case.description}: {captured}"
    with duckdb.connect(str(tmp_path / "demo.duckdb")) as warehouse:
        rows: list[tuple[str]] = warehouse.sql(
            "SELECT table_name FROM duckdb_tables() "
            "WHERE NOT internal AND NOT starts_with(table_name, '_sqlbuild')"
        ).fetchall()
    assert {name for (name,) in rows} == test_case.expected_tables, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        InvalidWorkJobTestCase(
            description="a clone job copying from its own target",
            files={
                "orchestration/jobs/copy_job.toml": 'name = "copy_job"\ndescription = "Copy."\nselect = "orders"\nclone = { from = "dev" }\n'
            },
            expected_fragments=(
                "orchestration/jobs/copy_job.toml:4:18: job copy_job: clone.from is 'dev'",
            ),
        ),
        InvalidWorkJobTestCase(
            description="a clone job copying from an unknown target",
            files={
                "orchestration/jobs/copy_job.toml": 'name = "copy_job"\ndescription = "Copy."\nselect = "orders"\nclone = { from = "staging" }\n'
            },
            expected_fragments=("job copy_job: clone.from names unknown target 'staging'",),
        ),
        InvalidWorkJobTestCase(
            description="a clone job selecting a Python asset",
            files={
                "python/nodes/assets/reader/asset.py": (
                    "from sqlbuild.assets import asset\nfrom sqlbuild.refs import model\n\n\n"
                    '@asset(depends_on=model("customers"))\n'
                    'def reader(ctx):\n    """Read customers."""\n'
                ),
                "orchestration/jobs/copy_job.toml": 'name = "copy_job"\ndescription = "Copy."\nselect = "customers+"\nclone = { from = "prod" }\n',
            },
            expected_fragments=(
                "job copy_job: a clone copies models, seeds, sources and functions, not asset:reader; exclude them",
            ),
        ),
        InvalidWorkJobTestCase(
            description="a group listing a janitor and a clone job",
            files={
                "orchestration/jobs/copy_job.toml": 'name = "copy_job"\ndescription = "Copy."\nselect = "orders"\nclone = { from = "prod" }\n',
                "orchestration/jobs/cleanup_job.toml": 'name = "cleanup_job"\ndescription = "Clean."\njanitor = {}\n',
                "orchestration/job_groups/daily_job_group.toml": 'name = "daily_job_group"\ndescription = "All."\njobs = ["copy_job", "cleanup_job"]\n',
            },
            expected_fragments=(
                "job group daily_job_group: copy_job is a clone job; only build jobs run in a group",
                "job group daily_job_group: cleanup_job is a janitor job; only build jobs run in a group",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_clone_or_janitor_job_that_cannot_run_when_compiling_then_the_compile_fails_naming_it(
    test_case: InvalidWorkJobTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    for relative_path, contents in {**_MODEL_FILES, **test_case.files}.items():
        destination: Path = tmp_path / relative_path
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(contents, encoding="utf-8")

    exit_code: int = main(["--project-dir", str(tmp_path), "--no-color", "compile"])
    captured: str = "".join(capsys.readouterr())

    assert exit_code != 0, f"{test_case.description}: {captured}"
    assert all(fragment in captured for fragment in test_case.expected_fragments), (
        f"{test_case.description}: {captured}"
    )
