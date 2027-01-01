"""A served DuckDB location with a scheduler, where people preview and run builds that name jobs."""

from __future__ import annotations

import json
import os
import shutil
import signal
import sqlite3
import subprocess
import sys
import time
from collections.abc import Callable, Iterable, Iterator
from contextlib import closing, contextmanager
from datetime import UTC, datetime
from itertools import accumulate
from pathlib import Path
from typing import Any, NamedTuple
from uuid import uuid4

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    SnapshotApi,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    location_process,
    run_sqb,
    snapshot_api,
    wait_for_generation,
    wait_for_location_work,
    wait_for_run,
    wait_for_warehouse_sync_health,
    write_server_config,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.person.helpers import (
    person_attempt,
    person_login,
    person_read,
    person_request,
    provision_person,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files

WAREHOUSE_REFUSAL: str = (
    "the requested warehouse is not configured for this target on this location; "
    "no warehouse statement ran"
)
JOB_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "orders"\nadapter = "duckdb"\n'
        '[connections.local]\ndatabase = "warehouse.duckdb"\n'
        '[targets.development]\nschema = "main"\n'
        '[vars]\namount = "1"\n'
    ),
    "sql/seeds/raw_orders.csv": "id\n1\n2\n",
    "sql/seeds/raw_orders.yml": (
        "seeds:\n  - name: raw_orders\n    description: Raw orders.\n    columns:\n"
        "      - name: id\n        type: INTEGER\n"
    ),
    "sql/models/orders.sql": (
        "MODEL (description 'Orders with their amount.', materialized incremental,\n"
        "  incremental_strategy append, cursor id, cursor_type integer);\n"
        'SELECT id, CAST(@@amount AS INTEGER) AS amount FROM __seed("raw_orders")\n'
    ),
    "orchestration/jobs/refresh_job.toml": (
        'name = "refresh_job"\ndescription = "Rebuild orders at the job amount."\n'
        'select = "orders"\n'
        '[settings]\nfull_refresh = true\nvars = { amount = "5" }\n'
    ),
    "orchestration/jobs/regional_job.toml": (
        'name = "regional_job"\ndescription = "Rebuild orders for a region."\n'
        'select = "orders"\n'
        '[settings]\nfull_refresh = true\nvars = { amount = "5", region = "north" }\n'
    ),
    "orchestration/jobs/limited_job.toml": (
        'name = "limited_job"\ndescription = "Orders, one at a time."\nselect = "orders"\n'
        "[settings]\nconcurrency = 1\n"
    ),
    "orchestration/jobs/warehouse_job.toml": (
        'name = "warehouse_job"\ndescription = "Orders on a reporting warehouse."\n'
        'select = "orders"\n'
        '[settings]\nwarehouse = "REPORTS_XS"\nvars = { amount = "5" }\n'
    ),
    "orchestration/jobs/changed_job.toml": (
        'name = "changed_job"\ndescription = "Orders when they changed."\nselect = "orders"\n'
        "[settings]\nchanged = true\n"
    ),
}
LOADER_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "orders"\nadapter = "duckdb"\n'
        '[connections.local]\ndatabase = "warehouse.duckdb"\n'
        '[targets.development]\nschema = "main"\n'
        '[targets.development.warehouses]\nloads = "LOADS_WH"\nstage = "STAGE_WH"\n'
        "[settings]\nconcurrency = 1\n"
    ),
    "sql/sources/loaded.yml": (
        "sources:\n"
        "  - name: raw_customers\n    description: Customers.\n    managed: true\n"
        "    table: raw_customers\n    columns:\n"
        "      - name: customer_id\n        type: BIGINT\n"
        "  - name: raw_inventory\n    description: Inventory.\n    managed: true\n"
        "    table: raw_inventory\n    columns:\n"
        "      - name: product_id\n        type: BIGINT\n"
    ),
    "python/nodes/loaders/loaded/raw_customers/loader.py": (
        '"""Two loaders that record each run in the warehouse log."""\n'
        "import os\n"
        "from pathlib import Path\n"
        "from sqlbuild.loaders import loader\n"
        "def _record(name):\n"
        '    with Path(os.environ["WAREHOUSE_LOG"]).open("a") as log:\n'
        '        log.write(f"{os.getpid()} LOAD {name}\\n")\n'
        "\n"
        "\n"
        "@loader(write_strategy='replace')\n"
        "def raw_customers(ctx):\n"
        '    """Load customers."""\n'
        '    _record("raw_customers")\n'
        '    return [{"customer_id": 7}]\n'
    ),
    "python/nodes/loaders/loaded/raw_inventory/loader.py": (
        '"""Two loaders that record each run in the warehouse log."""\n'
        "import os\n"
        "from pathlib import Path\n"
        "from sqlbuild.loaders import loader\n"
        "def _record(name):\n"
        '    with Path(os.environ["WAREHOUSE_LOG"]).open("a") as log:\n'
        '        log.write(f"{os.getpid()} LOAD {name}\\n")\n'
        "\n"
        "\n"
        "@loader(write_strategy='replace')\n"
        "def raw_inventory(ctx):\n"
        '    """Load inventory."""\n'
        '    _record("raw_inventory")\n'
        '    return [{"product_id": 1}]\n'
    ),
    "python/nodes/loaders/loaded/stage_inventory/loader.py": (
        '"""Two loaders that record each run in the warehouse log."""\n'
        "import os\n"
        "from pathlib import Path\n"
        "from sqlbuild.loaders import loader\n"
        "def _record(name):\n"
        '    with Path(os.environ["WAREHOUSE_LOG"]).open("a") as log:\n'
        '        log.write(f"{os.getpid()} LOAD {name}\\n")\n'
        "\n"
        "\n"
        '@loader(write_strategy="replace")\n'
        "def stage_inventory(ctx):\n"
        '    """Stage inventory in the loader\'s own relation; no source declares it."""\n'
        '    _record("stage_inventory")\n'
        '    return [{"product_id": 2}]\n'
    ),
    "python/nodes/loaders/loaded/__init__.py": (
        "from .raw_customers.loader import raw_customers\n"
        "from .raw_inventory.loader import raw_inventory\n"
        "from .stage_inventory.loader import stage_inventory\n"
    ),
    "sql/models/customers.sql": (
        "MODEL (description 'Loaded customers.', materialized table);\n"
        'SELECT customer_id FROM __source("raw_customers")\n'
    ),
    "orchestration/jobs/loads_job.toml": (
        'name = "loads_job"\ndescription = "Inventory loads on their own warehouse."\n'
        'select = "source:raw_inventory"\n'
        '[settings]\nwarehouse = "loads"\n'
    ),
    "orchestration/jobs/stage_job.toml": (
        'name = "stage_job"\ndescription = "Staged inventory on its own warehouse."\n'
        'select = "loader:stage_inventory"\n'
        '[settings]\nwarehouse = "stage"\n'
    ),
    "orchestration/jobs/customers_job.toml": (
        'name = "customers_job"\ndescription = "Customers."\nselect = "customers"\n'
    ),
}
# The loader project with a model that names its own warehouse, which a typed --warehouse replaces.
STAGED_CUSTOMERS_FILES: dict[str, str] = {
    **LOADER_PROJECT_FILES,
    "sql/models/customers.sql": (
        "MODEL (description 'Loaded customers.', materialized table, warehouse 'stage');\n"
        'SELECT customer_id FROM __source("raw_customers")\n'
    ),
}
# The job project whose warehouse job rebuilds orders at amount 7 on a warehouse whose
# variable the location leaves unset.
REPORTS_PROJECT_FILES: dict[str, str] = {
    **JOB_PROJECT_FILES,
    "sqlbuild_project.toml": JOB_PROJECT_FILES["sqlbuild_project.toml"]
    + '[targets.development.warehouses]\nreports = "${ENV:SQB_EXAMPLE_REPORTS_WH}"\n',
    "orchestration/jobs/warehouse_job.toml": (
        'name = "warehouse_job"\ndescription = "Orders on the reports warehouse."\n'
        'select = "orders"\n'
        '[settings]\nwarehouse = "reports"\nfull_refresh = true\nvars = { amount = "7" }\n'
    ),
}
# A function, a model calling it, and room for a job naming only the function.
BAND_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": JOB_PROJECT_FILES["sqlbuild_project.toml"],
    "sql/functions/sql/udf__order_band.sql": (
        "FUNCTION (description 'Size band of an order amount.', "
        "arguments (amount INT), returns VARCHAR);\n"
        "CASE WHEN amount >= 20 THEN 'large' ELSE 'small' END\n"
    ),
    "sql/models/raw_orders.sql": (
        "MODEL (description 'Raw orders.', materialized table);\n"
        "SELECT 1 AS order_id, 10 AS amount\n"
    ),
    "sql/models/stg_orders.sql": (
        "MODEL (description 'Staged orders.', materialized table);\n"
        'SELECT order_id, __udf("udf__order_band")(amount) AS band FROM __ref("raw_orders")\n'
    ),
}


def band_job(select: str, settings: str) -> str:
    """The band job selecting `select`, with `settings` as its [settings] lines."""
    return (
        f'name = "band_job"\ndescription = "Build the band function."\nselect = "{select}"\n'
        f"[settings]\n{settings}"
    )


# DuckDB with a session warehouse that logs each switch and the warehouse each connection opens on,
# showing the warehouse each node ran on.
WAREHOUSE_HOOK: str = (
    "import os\nfrom pathlib import Path\n"
    "from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter\n"
    "DuckDbAdapter.supports_session_warehouse = True\n"
    "def use_session_warehouse(self, *, connection, warehouse):\n"
    '    with Path(os.environ["WAREHOUSE_LOG"]).open("a") as log:\n'
    '        log.write(f"{os.getpid()} USE {warehouse}\\n")\n'
    "    self._session_warehouse = warehouse\n"
    "def current_session_warehouse(self, *, connection):\n"
    '    return getattr(self, "_session_warehouse", "HOME_WH")\n'
    "DuckDbAdapter.use_session_warehouse = use_session_warehouse\n"
    "DuckDbAdapter.current_session_warehouse = current_session_warehouse\n"
    "DuckDbAdapter.session_warehouse = current_session_warehouse\n"
    "_connect = DuckDbAdapter.connect\n"
    "def connect(self, config):\n"
    '    with Path(os.environ["WAREHOUSE_LOG"]).open("a") as log:\n'
    "        log.write(f\"{os.getpid()} CONNECT {config.get('warehouse') or 'HOME_WH'}\\n\")\n"
    "    return _connect(self, config)\n"
    "DuckDbAdapter.connect = connect\n"
)

GROUP_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "orders"\nadapter = "duckdb"\n'
        '[connections.local]\ndatabase = "warehouse.duckdb"\n'
        '[targets.development]\nschema = "main"\n'
    ),
    "sql/seeds/raw_orders.csv": "id\n1\n2\n",
    "sql/seeds/raw_orders.yml": (
        "seeds:\n  - name: raw_orders\n    description: Raw orders.\n    columns:\n"
        "      - name: id\n        type: INTEGER\n"
    ),
    "sql/functions/sql/udf__id_band.sql": (
        'FUNCTION (\n  description "Band of an id",\n  arguments (p_id INTEGER),\n'
        "  returns INTEGER,\n);\n\np_id * 10\n"
    ),
    "sql/models/orders.sql": (
        "MODEL (description 'Orders.', materialized table);\n"
        'SELECT __udf("udf__id_band")(id) AS id FROM __seed("raw_orders")\n'
    ),
    "sql/models/refunds.sql": (
        "MODEL (description 'Refunds.', materialized table);\n"
        'SELECT __udf("udf__id_band")(id) AS id FROM __seed("raw_orders") WHERE id > 1\n'
    ),
    "sql/models/order_summary.sql": (
        "MODEL (description 'Orders counted.', materialized table);\n"
        'SELECT COUNT(*) AS orders FROM __ref("orders")\n'
    ),
    "orchestration/jobs/reports_job.toml": (
        'name = "reports_job"\ndescription = "Count the orders."\nselect = "order_summary"\n'
    ),
    "orchestration/jobs/seeds_job.toml": (
        'name = "seeds_job"\ndescription = "Load the raw orders."\nselect = "raw_orders"\n'
    ),
    "orchestration/jobs/orders_job.toml": (
        'name = "orders_job"\ndescription = "Orders and the band function."\n'
        'select = "kind:function orders"\n[settings]\nwarehouse = "ORDERS_WH"\n'
    ),
    "orchestration/jobs/refunds_job.toml": (
        'name = "refunds_job"\ndescription = "Refunds and the band function."\n'
        'select = "kind:function refunds"\n[settings]\nwarehouse = "REFUNDS_WH"\n'
    ),
    "orchestration/job_groups/nightly_job_group.toml": (
        'name = "nightly_job_group"\n'
        'description = "The seed, orders and refunds, then the order summary."\n'
        'jobs = ["reports_job", "seeds_job", "orders_job", "refunds_job"]\n'
    ),
}

SOURCED_GROUP_FILES: dict[str, str] = {
    "sql/sources/raw.yml": (
        "sources:\n  - name: raw_orders_table\n    description: Raw orders as loaded.\n"
        "    table: raw_orders\n    columns:\n      - name: id\n        type: INTEGER\n"
    ),
    "sql/models/sourced_orders.sql": (
        "MODEL (description 'Orders from the source.', materialized table);\n"
        'SELECT id FROM __source("raw_orders_table")\n'
    ),
    "orchestration/jobs/orders_job.toml": (
        'name = "orders_job"\ndescription = "Orders and the band function."\n'
        'select = "kind:function orders sourced_orders"\n[settings]\nwarehouse = "ORDERS_WH"\n'
    ),
    "sql/models/sourced_refunds.sql": (
        "MODEL (description 'Refunded orders from the source.', materialized table);\n"
        'SELECT id FROM __source("raw_orders_table") WHERE id < 0\n'
    ),
    "orchestration/jobs/refunds_job.toml": (
        'name = "refunds_job"\ndescription = "Refunds and the band function."\n'
        'select = "kind:function refunds sourced_refunds"\n[settings]\nwarehouse = "REFUNDS_WH"\n'
    ),
}
"""A source over the built seed table, read by a model each of the orders and refunds jobs adds, so
both members' plans check source bindings."""

UNBUILT_GROUP_FILES: dict[str, str] = {
    "sql/models/late_orders.sql": (
        "MODEL (description 'Orders that arrived late.', materialized table);\n"
        'SELECT id FROM __seed("raw_orders") WHERE id > 1\n'
    ),
    "sql/models/late_summary.sql": (
        "MODEL (description 'Late orders counted.', materialized table);\n"
        'SELECT COUNT(*) AS orders FROM __ref("late_orders")\n'
    ),
    "orchestration/jobs/late_orders_job.toml": (
        'name = "late_orders_job"\ndescription = "Late orders."\nselect = "late_orders"\n'
    ),
    "orchestration/jobs/late_summary_job.toml": (
        'name = "late_summary_job"\ndescription = "Count late orders."\nselect = "late_summary"\n'
    ),
    "orchestration/job_groups/late_job_group.toml": (
        'name = "late_job_group"\ndescription = "Late orders, then their count."\n'
        'jobs = ["late_summary_job", "late_orders_job"]\n'
    ),
}
"""Models and a two-stage group added after the target was built, so neither exists there yet."""


class JobSettingsLocation(NamedTuple):
    api: SnapshotApi
    project: Path
    served: subprocess.Popen[bytes]
    log: Path
    scheduler: subprocess.Popen[bytes]
    scheduler_log: Path
    session: tuple[str, str]


def _built_project(tmp_path: Path, files: dict[str, str]) -> Path:
    """The project of `files`, built once on target development."""
    project: Path = tmp_path / "project"
    write_files(project_dir=project, files=files)
    built: subprocess.CompletedProcess[str] = run_sqb(project, "build", "--target", "development")
    assert built.returncode == 0, built.stderr
    return project


@contextmanager
def job_settings_location(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    files: dict[str, str] = JOB_PROJECT_FILES,
    environment: dict[str, str] | None = None,
    unbuilt: dict[str, str] | None = None,
) -> Iterator[JobSettingsLocation]:
    """Build the project, add the `unbuilt` files, serve it with a scheduler's local workers,
    and sign an admin in."""
    project: Path = _built_project(tmp_path, files)
    write_files(project_dir=project, files=unbuilt or {})
    with _served_location(tmp_path, monkeypatch, (project, project), environment) as location:
        yield location


@contextmanager
def edited_worker_location(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    files: dict[str, str],
    worker_files: dict[str, str],
) -> Iterator[JobSettingsLocation]:
    """[`job_settings_location`] whose workers run a copy of the built project with
    `worker_files` rewritten, as a checkout edited after the location published."""
    project: Path = _built_project(tmp_path, files)
    worker_project: Path = tmp_path / "worker-project"
    _ = shutil.copytree(project, worker_project)
    write_files(project_dir=worker_project, files=worker_files)
    with _served_location(tmp_path, monkeypatch, (project, worker_project), None) as location:
        yield location


@contextmanager
def _served_location(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    projects: tuple[Path, Path],
    environment: dict[str, str] | None,
) -> Iterator[JobSettingsLocation]:
    """Serve `projects`' first from a location and run its jobs from the second through a
    scheduler's local workers, with an admin signed in."""
    project, worker_project = projects
    executable: str = str(Path(sys.executable).with_name("sqb"))
    log: Path = tmp_path / "location.log"
    started: datetime = datetime.now(UTC)
    with (
        snapshot_api(
            tmp_path / "control",
            server_arguments=("--password-origin", "https://control.example.com"),
        ) as api,
        location_process(
            [
                executable,
                "--project-dir",
                str(project),
                "location-worker",
                "serve",
                "--server",
                api.url,
                "--location-id",
                api.location_id,
                "--target",
                "development",
            ],
            log,
            tmp_path / "location.stdout",
            env=os.environ | (environment or {}) | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
        ) as served,
    ):
        _ = wait_for_generation(api, "development", 1, served, log)
        _ = wait_for_warehouse_sync_health(
            api,
            {"failure": None, "tables": ["catalog", "consumption", "fingerprints"]},
            served,
            log,
            after=started,
        )
        configuration: Path = tmp_path / "server.toml"
        write_server_config(
            configuration,
            {
                "sandbox_workers": {
                    "local": [
                        {
                            "location": "orders",
                            "target": "development",
                            "server_url": api.url,
                            "slots": 1,
                            "project_dir": str(worker_project),
                            "executable": executable,
                        }
                    ]
                }
            },
        )
        control_store: Path = tmp_path / "control/.sqlbuild/control.sqlite3"
        monkeypatch.setenv("SQLBUILD_SCHEDULER_TEST_STORE", f"sqlite://{control_store}")
        scheduler_log: Path = tmp_path / "scheduler.log"
        with location_process(
            [
                executable,
                "scheduler",
                "--database-env",
                "SQLBUILD_SCHEDULER_TEST_STORE",
                "--config",
                str(configuration),
            ],
            scheduler_log,
            tmp_path / "scheduler.stdout",
            env=os.environ | (environment or {}),
        ) as scheduler:
            admin: dict[str, Any] = provision_person(
                tmp_path / "control", "create-user", "orders-admin"
            )
            yield JobSettingsLocation(
                api,
                project,
                served,
                log,
                scheduler,
                scheduler_log,
                person_login(api, admin["name"]),
            )


def preview(location: JobSettingsLocation, command: list[str]) -> dict[str, Any]:
    """The plan document of a person's Plan of `command`, frozen by the server like a run."""
    api: SnapshotApi = location.api
    request_id: str = str(uuid4())
    _ = person_request(
        api,
        f"/api/control/locations/{api.location_id}/targets/development/plans",
        body={"request_id": request_id, "command": command, "fresh": True},
        session=location.session,
    )
    result: dict[str, Any] = wait_for_location_work(api, request_id, location.served, location.log)
    outcome: dict[str, Any] = result["result_json"]["outcome"]
    assert outcome["kind"] == "plan", outcome
    return outcome["document"]


def dry_run(location: JobSettingsLocation, command: list[str]) -> dict[str, Any]:
    """A person's dry run of `command`, as the Plan page checks it before asking for a plan."""
    api: SnapshotApi = location.api
    return person_request(
        api,
        "/api/control/runs/adhoc/check",
        body={
            "location_id": api.location_id,
            "target": "development",
            "command": command,
            "priority": 0,
        },
        session=location.session,
    )


def adhoc_run(location: JobSettingsLocation, command: list[str]) -> dict[str, Any]:
    """A person's ad-hoc run of `command`, once the scheduler's worker finished it."""
    api: SnapshotApi = location.api
    run_id: str = str(uuid4())
    _ = person_request(
        api,
        "/api/control/runs/adhoc",
        body={
            "location_id": api.location_id,
            "target": "development",
            "run_id": run_id,
            "command": command,
            "reason": "Build what the job builds",
            "priority": 0,
        },
        session=location.session,
    )
    return wait_for_run(api, location.scheduler, location.scheduler_log, run_id=run_id)


def operator_session(location: JobSettingsLocation, control: Path) -> tuple[str, str]:
    """A signed-in Operator on the location's development target, who may view but not read SQL."""
    operator: dict[str, Any] = provision_person(control, "create-principal", "orders-operator")
    assert person_request(
        location.api,
        "/api/admin/roles",
        body={
            "principal_id": operator["principal_id"],
            "role": "operator",
            "location_id": location.api.location_id,
            "target": "development",
            "revoke": False,
        },
        session=location.session,
    ) == {"applied": True}
    return person_login(location.api, operator["name"])


def operator_check(
    location: JobSettingsLocation, control: Path, run_id: str, flags: tuple[str, ...]
) -> dict[str, Any]:
    """An Operator's dry run of rebuilding run `run_id` with `flags`, as the Plan page checks it."""
    return person_request(
        location.api,
        "/api/control/runs/adhoc/check",
        body={
            "location_id": location.api.location_id,
            "target": "development",
            "command": ["build", "--select", f"run:{run_id}", *flags],
            "priority": 0,
        },
        session=operator_session(location, control),
    )


def person_run(
    location: JobSettingsLocation, run_id: str, session: tuple[str, str]
) -> dict[str, Any]:
    """Run `run_id` as its page and the run list read it for the person signed in with `session`."""
    api: SnapshotApi = location.api
    family: dict[str, Any] = person_read(
        api,
        f"/api/control/locations/{api.location_id}/targets/development/runs/{run_id}/family",
        session=session,
    )
    listed: list[dict[str, Any]] = person_read(
        api,
        f"/api/control/locations/{api.location_id}/targets/development/runs",
        session=session,
    )["runs"]
    from_family: dict[str, Any] = {run["run_id"]: run for run in family["runs"]}[run_id]
    from_list: dict[str, Any] = {run["run_id"]: run for run in listed}[run_id]
    assert (from_list["command"], from_list["variables"]) == (
        from_family["command"],
        from_family["variables"],
    ), (from_list, from_family)
    return from_family


def rerun_nodes(
    location: JobSettingsLocation, source_run_id: str, nodes: list[str]
) -> dict[str, Any]:
    """A person's rerun of `nodes` of run `source_run_id` through the rerun API, once finished."""
    api: SnapshotApi = location.api
    run_id: str = str(uuid4())
    _ = person_request(
        api,
        "/api/control/runs/rerun",
        body={
            "run_id": run_id,
            "source_run_id": source_run_id,
            "from_failure": False,
            "reason": "Rebuild the summary",
            "priority": 0,
            "nodes": nodes,
        },
        session=location.session,
    )
    return wait_for_run(api, location.scheduler, location.scheduler_log, run_id=run_id)


def run_and_members(
    location: JobSettingsLocation, run_id: str
) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    """Run `run_id` as a person's runs list shows it, and its member runs in start order."""
    api: SnapshotApi = location.api
    runs: list[dict[str, Any]] = person_read(
        api,
        f"/api/control/locations/{api.location_id}/targets/development/runs",
        session=location.session,
    )["runs"]
    run: dict[str, Any] = next(filter(lambda listed: listed["run_id"] == run_id, runs))
    members: list[dict[str, Any]] = sorted(
        filter(lambda member: member["parent_run_id"] == run_id, runs),
        key=lambda member: member["started_at"] or "",
    )
    return run, members


def adhoc_attempt(location: JobSettingsLocation, command: list[str]) -> tuple[int, dict[str, Any]]:
    """A person's ad-hoc launch of `command`: its status code, and the launch or its refusal."""
    api: SnapshotApi = location.api
    return person_attempt(
        api,
        "/api/control/runs/adhoc",
        body={
            "location_id": api.location_id,
            "target": "development",
            "run_id": str(uuid4()),
            "command": command,
            "reason": "Build the group by hand",
            "priority": 0,
        },
        session=location.session,
    )


def job_run(
    location: JobSettingsLocation, job_key: str, select: tuple[str, ...] = ()
) -> dict[str, Any]:
    """A person's run of the published job `job_key`, narrowed to `select` when given, once the
    scheduler's worker finished it."""
    api: SnapshotApi = location.api
    run_id: str = str(uuid4())
    _ = person_request(
        api,
        "/api/control/runs",
        body={
            "location_id": api.location_id,
            "target": "development",
            "job_key": job_key,
            "run_id": run_id,
            "reason": "Run the job now",
            "priority": 0,
            "select": list(select),
        },
        session=location.session,
    )
    return wait_for_run(api, location.scheduler, location.scheduler_log, run_id=run_id)


def cli_plan(project: Path, command: list[str]) -> dict[str, Any]:
    """`sqb plan --json` of `command`'s selectors, as the command line plans them."""
    planned: subprocess.CompletedProcess[str] = run_sqb(
        project, "plan", "--target", "development", "--json", "--no-color", *command[1:]
    )
    return json.loads(planned.stdout)


def planned_actions(document: dict[str, Any]) -> dict[str, tuple[str, str]]:
    """Each planned model's action and reason."""
    return {
        model["name"]: (model["action"], model["reason"]) for model in document.get("models", [])
    }


def planned_members(document: dict[str, Any]) -> list[tuple[str, int, list[str], str | None]]:
    """Each member of a group plan: its job, stage, planned models and seeds, and its warehouse."""
    members: list[tuple[str, int, list[str], str | None]] = []
    for member in document["members"]:
        plan: dict[str, Any] = member["document"]
        names: list[str] = [model["name"] for model in plan.get("models", [])]
        names.extend(seed["name"] for seed in plan.get("seeds", []))
        warehouses: list[str] = [used["name"] for used in plan.get("job_warehouses", {}).values()]
        members.append(
            (member["job"], member["stage"], sorted(names), next(iter(warehouses), None))
        )
    return members


def job_keys(document: dict[str, Any]) -> dict[str, Any]:
    """The plan's keys about named jobs: full refresh, concurrency and warehouses."""
    keys: tuple[str, ...] = ("full_refresh_jobs", "job_concurrency", "job_warehouses", "changed")
    return {key: document[key] for key in document.keys() & set(keys)}


def error_code(document: dict[str, Any]) -> str | None:
    """The plan's error code, or None when it planned."""
    return document.get("error", {}).get("code")


def warehouse_switches(log: str) -> list[str]:
    """Each warehouse the warehouse log records a switch to, in order. Each line is the writing
    process's id, then USE, CONNECT or LOAD, then a warehouse or loader name."""
    lines: Iterable[list[str]] = (line.split(" ", 2) for line in log.splitlines())
    return [line[2] for line in filter(lambda line: line[1] == "USE", lines)]


def loader_warehouses(log: str, loaders: Iterable[str]) -> dict[str, str]:
    """Each of `loaders` with the warehouse current when the warehouse log records it ran: the last
    switch or connection its own process opened before it. Other processes, such as the served
    location's warehouse sync, write to the same log at the same time."""
    lines: list[list[str]] = [line.split(" ", 2) for line in log.splitlines()]
    current: list[dict[str, str]] = list(
        accumulate(
            lines,
            lambda by_process, line: (
                by_process
                | {
                    line[0]: {"USE": line[2], "CONNECT": line[2]}.get(
                        line[1], by_process.get(line[0], "HOME_WH")
                    )
                }
            ),
            initial={},
        )
    )
    ran: dict[str, str] = dict(
        (line[2], by_process.get(line[0], "HOME_WH"))
        for line, by_process in filter(
            lambda pair: pair[0][1] == "LOAD", zip(lines, current[1:], strict=True)
        )
    )
    return {loader: ran.get(loader, "did not run") for loader in loaders}


def changed_builds(control_store: Path) -> int:
    """How many changed-build reports the control store holds."""
    with closing(sqlite3.connect(control_store)) as connection:
        return connection.execute("SELECT COUNT(*) FROM sqb_changed_builds").fetchone()[0]


def wait_for_changed_build(control_store: Path) -> None:
    """Wait until the location reported what changed after its first sync, its last planning."""
    deadline: float = time.monotonic() + 60
    while not changed_builds(control_store):
        assert time.monotonic() < deadline, "the location never reported its changed build"
        time.sleep(0.5)
    time.sleep(2)


def runtime_pids(supervisor: int) -> list[int]:
    """The interpreters `sqb location-worker serve` compiles and plans in: its runtime children."""
    found: bytes = subprocess.check_output(
        ["pgrep", "-P", str(supervisor), "-f", "location runtime"]
    )
    return [int(pid) for pid in found.split()]


def signal_runtimes(interpreters: list[int], number: signal.Signals) -> None:
    """Send `number` to each of `interpreters`."""
    _ = [os.kill(interpreter, number) for interpreter in interpreters]


def work_path(location: JobSettingsLocation, kind: str) -> str:
    """The person API path of `kind` work on the development target."""
    return f"/api/control/locations/{location.api.location_id}/targets/development/{kind}"


def ask_work(location: JobSettingsLocation, kind: str) -> str:
    """Ask for a plan or a republish as the signed-in person; its request id."""
    request_id: str = str(uuid4())
    bodies: dict[str, dict[str, Any]] = {
        "plans": {"request_id": request_id, "command": ["build"], "fresh": True},
        "republish": {"request_id": request_id, "reason": "deploy"},
    }
    _ = person_request(
        location.api, work_path(location, kind), body=bodies[kind], session=location.session
    )
    return request_id


def read_work(location: JobSettingsLocation, kind: str, request_id: str) -> dict[str, Any]:
    """A person's read of one plan summary or republish."""
    suffixes: dict[str, str] = {"plans": f"/{request_id}/summary", "republish": f"/{request_id}"}
    return person_read(
        location.api, work_path(location, kind) + suffixes[kind], session=location.session
    )


def work_pending(location: JobSettingsLocation, kind: str, request_id: str) -> bool:
    """Whether the work still waits for a result."""
    read: dict[str, Any] = read_work(location, kind, request_id)
    return {"plans": not read.get("outcome"), "republish": read.get("state") == "pending"}[kind]


def work_failure(kind: str, finished: dict[str, Any]) -> str | None:
    """The failure message of finished work; `None` when it succeeded."""
    failures: dict[str, Callable[[], str | None]] = {
        "plans": lambda: (finished["outcome"]["document"].get("error") or {}).get("message"),
        "republish": lambda: finished.get("error"),
    }
    return failures[kind]()


def wait_for_step(location: JobSettingsLocation, kind: str, step: str, request_id: str) -> None:
    """Wait until the waiting work reports `step`."""
    deadline: float = time.monotonic() + 60
    read: dict[str, Any] = read_work(location, kind, request_id)
    while (read.get("progress") or {}).get("step") != step:
        assert location.served.poll() is None, location.log.read_text()
        assert time.monotonic() < deadline, f"{kind} {request_id} never reported {step}: {read}"
        time.sleep(0.5)
        read = read_work(location, kind, request_id)


def wait_for_finish(
    location: JobSettingsLocation, kind: str, request_id: str, seconds: float
) -> dict[str, Any]:
    """Wait up to `seconds` for the work to finish; its finished read."""
    deadline: float = time.monotonic() + seconds
    while work_pending(location, kind, request_id):
        assert time.monotonic() < deadline, f"{kind} {request_id} did not finish in {seconds}s"
        time.sleep(1)
    return read_work(location, kind, request_id)
