"""Real-CLI coverage of `targets`: Python nodes and jobs must name real targets, and the plan says which nodes are not on its target."""

from __future__ import annotations

import re
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    DeclaredTargetsBuildTestCase,
    DeclaredTargetsCompileTestCase,
    DeclaredTargetsPlanTestCase,
    DeclaredTargetsRoundTripTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_PROJECT: str = (
    'extra_paths = ["runs.txt"]\n'
    'name = "crm"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
    '[connection]\ndatabase = "crm.duckdb"\n\n'
    '[targets.dev]\nschema = "dev"\n\n[targets.prod]\nschema = "prod"\n'
)
_ORDERS: str = "MODEL (description 'Orders.');\nSELECT 1 AS order_id\n"
_UNKNOWN: str = r"targets names unknown target 'prdo'; the project's targets are dev, prod"
_RAN: str = (
    "from pathlib import Path\n\n\n"
    "def ran(name: str) -> None:\n"
    "    with (Path(__file__).parents[2] / 'runs.txt').open('a') as runs:\n"
    "        runs.write(name + '\\n')\n"
)
_RUN_NODES: dict[str, str] = {
    "python/nodes/ran.py": _RAN,
    "python/nodes/crm/push/asset.py": (
        "from python.nodes.ran import ran\n"
        "from sqlbuild.assets import asset\n"
        "from sqlbuild.refs import model\n\n\n"
        '@asset(targets=["prod"], depends_on=model("orders"))\n'
        "def push_to_crm(ctx):\n"
        '    """Push orders to the CRM."""\n'
        '    ran("push_to_crm")\n'
    ),
    "python/nodes/crm/notify/asset.py": (
        "from python.nodes.crm.push.asset import push_to_crm\n"
        "from python.nodes.ran import ran\n"
        "from sqlbuild.assets import asset\n\n\n"
        "@asset(depends_on=[push_to_crm])\n"
        "def notify_crm(ctx):\n"
        '    """Tell the CRM a push finished."""\n'
        '    ran("notify_crm")\n'
    ),
    "python/nodes/crm/export/asset.py": (
        "from python.nodes.ran import ran\n"
        "from sqlbuild.assets import asset\n"
        "from sqlbuild.refs import model\n\n\n"
        '@asset(depends_on=model("orders"))\n'
        "def export_orders(ctx):\n"
        '    """Export orders on every target."""\n'
        '    ran("export_orders")\n'
    ),
    "python/nodes/crm/accounts/asset.py": (
        "from python.nodes.ran import ran\n"
        "from sqlbuild.assets import asset\n"
        "from sqlbuild.discovery import Discovered, Item, discover\n\n\n"
        '@discover(targets=["prod"])\n'
        "def crm_accounts() -> Discovered:\n"
        '    """CRM accounts, which only production reaches."""\n'
        '    ran("crm_accounts")\n'
        '    return Discovered(items=[Item(id="a")])\n\n\n'
        "@asset(for_each=crm_accounts)\n"
        "def sync_account(ctx):\n"
        '    """Sync one CRM account."""\n'
        '    ran("sync_account")\n'
    ),
    "python/nodes/loaders/crm/loader.py": (
        "from python.nodes.ran import ran\n"
        "from sqlbuild.loaders import loader\n\n\n"
        '@loader(write_strategy="replace", targets=["prod"])\n'
        "def crm_contacts(ctx):\n"
        '    """CRM contacts."""\n'
        '    ran("crm_contacts")\n'
        '    return [{"contact_id": 1}]\n'
    ),
    "sql/sources/crm.yml": (
        "sources:\n  - name: crm_contacts\n    description: Contacts.\n    managed: true\n"
    ),
    "sql/models/contacts.sql": (
        "MODEL (description 'Contacts.', materialized table);\n"
        'SELECT contact_id FROM __source("crm_contacts")\n'
    ),
    "python/nodes/crm/checks.py": (
        "from python.nodes.ran import ran\n"
        "from sqlbuild.checks import check\n"
        "from sqlbuild.refs import model\n\n\n"
        '@check(targets=["prod"], depends_on=model("orders"))\n'
        "def crm_accepts_orders(ctx):\n"
        '    """The CRM accepts every order."""\n'
        '    ran("crm_accepts_orders")\n'
        "    return True\n"
    ),
}
_ROUND_TRIP_LOADER: str = (
    "from python.nodes.crm.export.asset import export_orders\n"
    "from python.nodes.ran import ran\n"
    "from sqlbuild.loaders import loader\n\n\n"
    '@loader(write_strategy="replace", targets=["prod"], depends_on=[export_orders])\n'
    "def crm_contacts(ctx):\n"
    '    """CRM contacts, loaded after the export reaches the CRM."""\n'
    '    ran("crm_contacts")\n'
    '    return [{"contact_id": 1}]\n'
)


@pytest.mark.parametrize(
    "test_case",
    [
        DeclaredTargetsCompileTestCase(
            description="an asset naming real targets compiles",
            path="python/nodes/crm/nodes/asset.py",
            source=(
                "from sqlbuild.assets import asset\n\n\n"
                '@asset(targets=["dev", "prod"])\ndef push_to_crm(ctx):\n'
                '    """Push to the CRM."""\n'
            ),
            expected_exit_code=0,
            expected_output_patterns=(),
        ),
        DeclaredTargetsCompileTestCase(
            description="an asset naming an unknown target fails, naming the asset and the name",
            path="python/nodes/crm/nodes/asset.py",
            source=(
                "from sqlbuild.assets import asset\n\n\n"
                '@asset(targets=["prod", "prdo"])\ndef push_to_crm(ctx):\n'
                '    """Push to the CRM."""\n'
            ),
            expected_exit_code=1,
            expected_output_patterns=(
                r"python/nodes/crm/nodes/asset\.py: asset push_to_crm: " + _UNKNOWN,
            ),
        ),
        DeclaredTargetsCompileTestCase(
            description="a for_each asset and its discover function are checked alike",
            path="python/nodes/crm/nodes/asset.py",
            source=(
                "from sqlbuild.assets import asset\n"
                "from sqlbuild.discovery import Discovered, Item, discover\n\n\n"
                '@discover(targets=["prdo"])\ndef accounts() -> Discovered:\n'
                '    """CRM accounts."""\n    return Discovered(items=[Item(id="a")])\n\n\n'
                '@asset(for_each=accounts, targets=["prdo"])\ndef sync_account(ctx):\n'
                '    """Sync one account."""\n'
            ),
            expected_exit_code=1,
            expected_output_patterns=(
                r"discover accounts: " + _UNKNOWN,
                r"asset sync_account: " + _UNKNOWN,
            ),
        ),
        DeclaredTargetsCompileTestCase(
            description="a for_each asset naming a target its set is not on fails",
            path="python/nodes/crm/nodes/asset.py",
            source=(
                "from sqlbuild.assets import asset\n"
                "from sqlbuild.discovery import Discovered, Item, discover\n\n\n"
                '@discover(targets=["prod"])\ndef accounts() -> Discovered:\n'
                '    """CRM accounts."""\n    return Discovered(items=[Item(id="a")])\n\n\n'
                '@asset(for_each=accounts, targets=["dev", "prod"])\ndef sync_account(ctx):\n'
                '    """Sync one account."""\n'
            ),
            expected_exit_code=1,
            expected_output_patterns=(r"for_each set accounts exists only on prod, not on dev",),
        ),
        DeclaredTargetsCompileTestCase(
            description="a check naming an unknown target fails",
            path="python/nodes/crm/checks.py",
            source=(
                "from sqlbuild.checks import check\n"
                "from sqlbuild.refs import model\n\n\n"
                '@check(targets=["prdo"], depends_on=model("orders"))\n'
                "def crm_accepts_orders(ctx):\n"
                '    """The CRM accepts every order."""\n    return True\n'
            ),
            expected_exit_code=1,
            expected_output_patterns=(r"check crm_accepts_orders: " + _UNKNOWN,),
        ),
        DeclaredTargetsCompileTestCase(
            description="a loader naming an unknown target fails, and targets is not a SQLLoad setting",
            path="python/nodes/loaders/crm/loader.py",
            source=(
                "from sqlbuild.loaders import loader\n\n\n"
                "@loader(write_strategy='append', targets=['prdo'])\ndef crm_contacts(ctx):\n"
                "    '''CRM contacts.'''\n    return [{'contact_id': 1}]\n"
            ),
            expected_exit_code=1,
            expected_output_patterns=(r"loader crm_contacts: " + _UNKNOWN,),
        ),
        DeclaredTargetsCompileTestCase(
            description="a job naming an unknown target fails, even though it never runs on this one",
            path="orchestration/jobs/crm_job.toml",
            source=(
                'name = "crm_job"\ndescription = "Push to the CRM."\n'
                'select = "orders"\ntargets = ["prdo"]\n'
            ),
            expected_exit_code=1,
            expected_output_patterns=(r"crm_job\.toml:\d+:\d+: job crm_job: " + _UNKNOWN,),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_declared_targets_when_compiling_then_each_must_name_a_real_target(
    tmp_path: Path, test_case: DeclaredTargetsCompileTestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="crm",
        repo_files={
            "sqlbuild_project.toml": _PROJECT,
            "sql/models/orders.sql": _ORDERS,
            test_case.path: test_case.source,
        },
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )
    output: str = result.stdout + result.stderr

    assert result.returncode == test_case.expected_exit_code, output
    for pattern in test_case.expected_output_patterns:
        assert re.search(pattern, output), output


@pytest.mark.parametrize(
    "test_case",
    [
        DeclaredTargetsPlanTestCase(
            description="on dev the prod-only asset is not on this target",
            target="dev",
            expected_output_patterns=(
                r"push_to_crm\b.*asset · not on this target \(only prod\)",
                r"notify_crm\b.*asset · skips: upstream push_to_crm is only on prod",
                r"export_orders\b.*asset \(new\)",
                r"Loader 'crm_contacts' is only on prod",
            ),
            unexpected_output_patterns=(),
        ),
        DeclaredTargetsPlanTestCase(
            description="on prod every node is planned as usual",
            target="prod",
            expected_output_patterns=(
                r"push_to_crm\b.*asset \(new\)",
                r"notify_crm\b.*asset \(new\)",
            ),
            unexpected_output_patterns=(r"not on this target", r"skips:", r"is only on"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_prod_only_python_nodes_when_planning_then_other_targets_show_them_not_on_this_target(
    tmp_path: Path, test_case: DeclaredTargetsPlanTestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="crm",
        repo_files={
            "sqlbuild_project.toml": _PROJECT,
            "sql/models/orders.sql": _ORDERS,
            **_RUN_NODES,
        },
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan", "--target", test_case.target), project_dir=project_dir
    )
    output: str = result.stdout + result.stderr

    assert result.returncode == 0, output
    for pattern in test_case.expected_output_patterns:
        assert re.search(pattern, output), output
    for pattern in test_case.unexpected_output_patterns:
        assert not re.search(pattern, output), output


@pytest.mark.parametrize(
    "test_case",
    [
        DeclaredTargetsBuildTestCase(
            description=(
                "on dev the prod-only asset, discovery and check never run, and the dependent skips"
            ),
            flags=("--target", "dev"),
            expected_output_patterns=(
                r"push_to_crm\b.*not on this target \(only prod\)",
                r"notify_crm\b.*upstream \S*push_to_crm was not run",
                r"crm_contacts\b.*not on this target \(only prod\)",
                r"contacts\b.*upstream \S*crm_contacts was not run",
            ),
            expected_runs=("export_orders",),
        ),
        DeclaredTargetsBuildTestCase(
            description="on dev a requested discovery still never calls the prod-only discover function",
            flags=("--discover", "--target", "dev"),
            expected_output_patterns=(),
            expected_runs=("export_orders",),
        ),
        DeclaredTargetsBuildTestCase(
            description="without --target a requested discovery uses the default target, dev",
            flags=("--discover",),
            expected_output_patterns=(),
            expected_runs=("export_orders",),
        ),
        DeclaredTargetsBuildTestCase(
            description="on prod every node runs",
            flags=("--discover", "--target", "prod"),
            expected_output_patterns=(),
            expected_runs=(
                "crm_accepts_orders",
                "crm_accounts",
                "crm_contacts",
                "export_orders",
                "notify_crm",
                "push_to_crm",
                "sync_account",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_prod_only_python_nodes_when_building_then_other_targets_never_run_them_and_skip_their_dependents(
    tmp_path: Path, test_case: DeclaredTargetsBuildTestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="crm",
        repo_files={
            "sqlbuild_project.toml": _PROJECT,
            "sql/models/orders.sql": _ORDERS,
            **_RUN_NODES,
        },
    )
    runs_file: Path = project_dir / "runs.txt"
    runs_file.touch()
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", *test_case.flags),
        project_dir=project_dir,
    )
    output: str = result.stdout + result.stderr

    assert result.returncode == 0, output
    for pattern in test_case.expected_output_patterns:
        assert re.search(pattern, output), output
    assert tuple(sorted(runs_file.read_text().split())) == test_case.expected_runs, output


@pytest.mark.parametrize(
    "test_case",
    [
        DeclaredTargetsRoundTripTestCase(
            description="on dev the prod-only loader never runs",
            target="dev",
            expected_runs=("export_orders",),
        ),
        DeclaredTargetsRoundTripTestCase(
            description="on prod the loader runs after the asset",
            target="prod",
            expected_runs=("crm_contacts", "export_orders"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_prod_only_loader_after_an_asset_when_building_then_other_targets_never_run_it(
    tmp_path: Path, test_case: DeclaredTargetsRoundTripTestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="crm",
        repo_files={
            "sqlbuild_project.toml": _PROJECT
            + "\n[settings]\nallow_warehouse_round_trips = true\n",
            "sql/models/orders.sql": _ORDERS,
            "python/nodes/ran.py": _RAN,
            "python/nodes/crm/export/asset.py": _RUN_NODES["python/nodes/crm/export/asset.py"],
            "python/nodes/loaders/crm/loader.py": _ROUND_TRIP_LOADER,
            "sql/sources/crm.yml": _RUN_NODES["sql/sources/crm.yml"],
            "sql/models/contacts.sql": _RUN_NODES["sql/models/contacts.sql"],
        },
    )
    runs_file: Path = project_dir / "runs.txt"
    runs_file.touch()
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--target", test_case.target), project_dir=project_dir
    )
    output: str = result.stdout + result.stderr

    assert result.returncode == 0, output
    assert tuple(sorted(runs_file.read_text().split())) == test_case.expected_runs, output
