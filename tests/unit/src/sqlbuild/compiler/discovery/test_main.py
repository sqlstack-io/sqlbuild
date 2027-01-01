from __future__ import annotations

from collections.abc import Callable
from pathlib import Path
from unittest.mock import call, patch

import pytest

from sqlbuild._native import (
    DiscoveredProjectInputs,
    DiscoveredSqlTestBlock,
    DiscoveryConflictError,
    ProjectConfigError,
    ProjectLayoutError,
    SourceEntry,
    SourceParseError,
    SourceWriteStrategy,
    TargetConfig,
    discover_project_inputs,
    resolve_target_config,
)
from sqlbuild.observability import EventDispatcher, LifecycleEvent, dispatcher_scope
from tests.unit.src.sqlbuild.compiler.discovery._test_helpers import (
    base_repo_files,
    named_source_entry,
)
from tests.unit.src.sqlbuild.compiler.discovery._test_types import (
    ConnectionRolesTestCase,
    DiscoverFactoryValidationTestCase,
    DiscoverProjectInputsErrorTestCase,
    DiscoverProjectInputsTestCase,
    DiscoverUniqueTestNameTestCase,
    DiscoveryLifecycleTestCase,
    DiscoveryRelevantCountTestCase,
    LoadDiscoveryTestCase,
    LoadErrorTestCase,
    LoaderSettingsTestCase,
    ProjectPythonPathAcceptanceTestCase,
    SourceConnectionErrorTestCase,
    TemplatedSourceConnectionTestCase,
)
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files

_SHOP_PROJECT: str = (
    'name = "demo"\nadapter = "duckdb"\n\n'
    '[connections.local]\ndatabase = "demo.duckdb"\n\n'
    '[connections.shop_db]\nkind = "postgres"\nhost = "db"\nuser = "reader"\n'
    'dbname = "shop"\npassword = "${ENV:SHOP_PASSWORD_NOT_SET}"\n\n'
    '[targets.dev]\nconnection = "local"\nschema = "dev"\n'
)
_SHOP_LOAD: str = """load:
  name: shop
  kind: postgres
  connection: shop_db
  include: [public.orders]
  write_strategy: merge
  tables:
    public.orders:
      unique_key: id
sources:
  - name: shop__orders
    description: Orders
    columns:
      - name: id
        type: BIGINT
"""
_SHOP_LOADS: str = """load_defaults:
  kind: postgres
  connection: shop_db
  write_strategy: append
loads:
  - name: shop
    include: [public.orders]
  - name: support
    include: [public.tickets]
    write_strategy: replace
sources:
  - name: shop__orders
"""
_TICKETS_MODEL: str = """MODEL (
  materialized view,
  description "Ticket ids"
);

select id from __source("support__tickets")
"""
_CUSTOMER_IDS_MODEL: str = """MODEL (
  materialized view,
  description "Customer ids"
);

select id from __source("shop__customers")
"""
_WAREHOUSE_AND_SHOP: str = (
    'name = "demo"\nadapter = "duckdb"\n\n'
    '[connections.local]\ndatabase = "demo.duckdb"\n\n'
    '[connections.shop]\nkind = "http"\nbase_url = "https://shop.example"\n'
    'auth = { kind = "bearer" }\ntoken = "${env:SHOP_TOKEN_NOT_SET}"\nrate_limit = "10/s"\n\n'
)
_LAKE_CONNECTION: str = (
    'name = "demo"\nadapter = "duckdb"\n\n[connections.lake]\nkind = "databricks"\n'
    'server_hostname = "dbc-1.cloud.databricks.com"\nclient_id = "reader"\n'
    'client_secret = "secret"\ncatalog = "main"\n'
)


@pytest.mark.parametrize(
    "test_case",
    [
        DiscoverProjectInputsTestCase(
            description="discovers raw project inputs across authored project surfaces",
            repo_files=base_repo_files()
            | {
                "sql/models/staging/orders.sql": "MODEL ();\n\nselect 1\n",
                "sql/models/staging/schema.yml": "models: []\n",
                "sql/sources/raw.yml": """
sources:
  - name: raw_orders
    managed: true
    schema: public
    table: orders
""".strip()
                + "\n",
                "sql/seeds/country_codes.csv": "country_code,country_name\nUS,United States\n",
                "sql/seeds/lookups.yml": """
seeds:
  - name: country_codes
    columns:
      - name: country_code
        type: VARCHAR
      - name: country_name
        type: VARCHAR
""".strip()
                + "\n",
                "tests/unit/orders_test.sql": "TEST ();\nSELECT 1\n",
                "tests/legacy_orders.sql": "TEST ();\nSELECT 2\n",
                "tests/scenarios/revenue/revenue__customer_refund.sql": """
SCENARIO (description "Customer refund", tags ["revenue"]);

WITH
__expected__daily_revenue AS (
  SELECT 1 AS order_id
)
SELECT 1
""",
                "sql/audits/generic/not_null.sql": "AUDIT ();\nSELECT 1\n",
                "sql/macros/python/name_helpers.py": "def slug() -> str:\n    return 'slug'\n",
                "python/nodes/loaders/raw_orders/loader.py": """
from sqlbuild.loaders import loader

@loader(name="raw_orders")
def fetch_orders(ctx):
    return []
""",
                "python/nodes/tasks/windows/asset.py": """
from sqlbuild.assets import asset

@asset(tags=("api",), group="ingestion")
def fetch_window(ctx):
    return {"window": "today"}
""",
                "python/nodes/assets/exports/asset.py": """
from sqlbuild.assets import asset

@asset(columns=[{"name": "customer_id", "type": "string"}])
def export_customers(ctx):
    return {"uri": "s3://exports/customers.parquet"}
""",
                "python/nodes/checks/exports/checks.py": """
from sqlbuild.checks import check
from python.nodes.assets.exports.asset import export_customers

@check(depends_on=export_customers, severity="warn")
def export_customers_exists(ctx):
    return True
""",
                "sql/hooks/python/notifications.py": """
from sqlbuild.hooks import hook

@hook(name="notify_success")
def notify_success(ctx):
    return None
""",
                "python/providers/slack.py": """
from sqlbuild.providers import Provider

class SlackProvider(Provider):
    channel: str = "#alerts"
""",
                "target/manifest.json": '{"metadata": {"dbt_schema_version": "v12"}}\n',
                "python/adapter.py": "class ExampleAdapter:\n    pass\n",
                "sqlbuild_local.toml": 'target = "dev"\n',
            },
            expected_model_paths=("sql/models/staging/orders.sql",),
            expected_model_header_values=({},),
            expected_model_query_sql=("select 1",),
            expected_schema_paths=("sql/models/staging/schema.yml", "sql/seeds/lookups.yml"),
            expected_schema_model_names=((), ()),
            expected_schema_seed_names=((), ("country_codes",)),
            expected_source_paths=("sql/sources/raw.yml",),
            expected_source_entry_names=(("raw_orders",),),
            expected_seed_paths=("sql/seeds/country_codes.csv",),
            expected_test_paths=("tests/unit/orders_test.sql",),
            expected_test_block_indexes=(1,),
            expected_test_block_names=(None,),
            expected_test_block_sql_bodies=("SELECT 1",),
            expected_scenario_paths=("tests/scenarios/revenue/revenue__customer_refund.sql",),
            expected_scenario_names=("revenue__customer_refund",),
            expected_scenario_header_values=(
                {"description": "Customer refund", "tags": ["revenue"]},
            ),
            expected_scenario_sql_bodies=(
                "WITH\n__expected__daily_revenue AS (\n  SELECT 1 AS order_id\n)\nSELECT 1",
            ),
            expected_audit_paths=("sql/audits/generic/not_null.sql",),
            expected_audit_block_indexes=(1,),
            expected_audit_block_names=(None,),
            expected_audit_block_sql_bodies=("SELECT 1",),
            expected_macro_paths=("sql/macros/python/name_helpers.py",),
            expected_loader_names=("raw_orders",),
            expected_adapter_path="python/adapter.py",
            expected_asset_names=("export_customers", "fetch_window"),
            expected_check_names=("export_customers_exists",),
            expected_hook_names=("notify_success",),
            expected_provider_names=("slack_provider",),
            expected_provider_paths=("python/providers/slack.py",),
            expected_provider_class_names=("SlackProvider",),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_project_repo_slice_when_discovering_inputs_then_it_returns_expected_raw_inventory(
    test_case: DiscoverProjectInputsTestCase,
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(tmp_path, test_case.repo_files)

    discovered_inputs: object = discover_project_inputs(project_dir=tmp_path)

    assert (
        tuple(str(model_file.relative_path) for model_file in discovered_inputs.model_files)
        == test_case.expected_model_paths
    )
    assert (
        tuple(model_file.header_values for model_file in discovered_inputs.model_files)
        == test_case.expected_model_header_values
    )
    assert (
        tuple(model_file.query_sql for model_file in discovered_inputs.model_files)
        == test_case.expected_model_query_sql
    )
    assert (
        tuple(str(schema_file.relative_path) for schema_file in discovered_inputs.schema_files)
        == test_case.expected_schema_paths
    )
    actual_schema_model_names: list[tuple[str, ...]] = []
    actual_schema_seed_names: list[tuple[str, ...]] = []
    for schema_file in discovered_inputs.schema_files:
        model_names: list[str] = []
        for model_entry in schema_file.model_entries:
            model_names.append(model_entry.name)
        actual_schema_model_names.append(tuple(model_names))
        seed_names: list[str] = []
        for seed_entry in schema_file.seed_entries:
            seed_names.append(seed_entry.name)
        actual_schema_seed_names.append(tuple(seed_names))
    assert tuple(actual_schema_model_names) == test_case.expected_schema_model_names
    assert tuple(actual_schema_seed_names) == test_case.expected_schema_seed_names
    assert (
        tuple(str(source_file.relative_path) for source_file in discovered_inputs.source_files)
        == test_case.expected_source_paths
    )
    actual_source_entry_names: list[tuple[str, ...]] = []
    for source_file in discovered_inputs.source_files:
        source_names: list[str] = []
        for source_entry in source_file.source_entries:
            source_names.append(source_entry.name)
        actual_source_entry_names.append(tuple(source_names))
    assert tuple(actual_source_entry_names) == test_case.expected_source_entry_names
    assert (
        tuple(str(seed_file.relative_path) for seed_file in discovered_inputs.seed_files)
        == test_case.expected_seed_paths
    )
    assert (
        tuple(str(test_file.relative_path) for test_file in discovered_inputs.test_files)
        == test_case.expected_test_paths
    )
    assert (
        tuple(block.test_index for block in discovered_inputs.test_files[0].blocks)
        == test_case.expected_test_block_indexes
    )
    assert (
        tuple(block.name for block in discovered_inputs.test_files[0].blocks)
        == test_case.expected_test_block_names
    )
    assert (
        tuple(block.sql_body for block in discovered_inputs.test_files[0].blocks)
        == test_case.expected_test_block_sql_bodies
    )
    assert (
        tuple(
            str(scenario_file.relative_path) for scenario_file in discovered_inputs.scenario_files
        )
        == test_case.expected_scenario_paths
    )
    assert (
        tuple(scenario_file.name for scenario_file in discovered_inputs.scenario_files)
        == test_case.expected_scenario_names
    )
    assert (
        tuple(scenario_file.header_values for scenario_file in discovered_inputs.scenario_files)
        == test_case.expected_scenario_header_values
    )
    assert (
        tuple(scenario_file.sql_body for scenario_file in discovered_inputs.scenario_files)
        == test_case.expected_scenario_sql_bodies
    )
    assert (
        tuple(str(audit_file.relative_path) for audit_file in discovered_inputs.audit_files)
        == test_case.expected_audit_paths
    )
    assert (
        tuple(block.audit_index for block in discovered_inputs.audit_files[0].blocks)
        == test_case.expected_audit_block_indexes
    )
    assert (
        tuple(block.name for block in discovered_inputs.audit_files[0].blocks)
        == test_case.expected_audit_block_names
    )
    assert (
        tuple(block.sql_body for block in discovered_inputs.audit_files[0].blocks)
        == test_case.expected_audit_block_sql_bodies
    )
    assert (
        tuple(str(macro_file.relative_path) for macro_file in discovered_inputs.macro_files)
        == test_case.expected_macro_paths
    )
    assert (
        tuple(loader_function.name for loader_function in discovered_inputs.loader_functions)
        == test_case.expected_loader_names
    )
    assert (
        tuple(asset_function.name for asset_function in discovered_inputs.asset_functions)
        == test_case.expected_asset_names
    )
    assert (
        tuple(check_function.name for check_function in discovered_inputs.check_functions)
        == test_case.expected_check_names
    )
    assert (
        tuple(hook_function.name for hook_function in discovered_inputs.hook_functions)
        == test_case.expected_hook_names
    )
    assert (
        tuple(provider.name for provider in discovered_inputs.providers)
        == test_case.expected_provider_names
    )
    assert (
        tuple(str(provider.relative_path) for provider in discovered_inputs.providers)
        == test_case.expected_provider_paths
    )
    assert (
        tuple(provider.provider_class.__name__ for provider in discovered_inputs.providers)
        == test_case.expected_provider_class_names
    )
    assert tuple(provider.settings.__class__ for provider in discovered_inputs.providers) == tuple(
        provider.provider_class for provider in discovered_inputs.providers
    )
    adapter_paths: tuple[str | None, ...] = (
        None,
        str(getattr(discovered_inputs.adapter_file, "relative_path", "")),
    )
    assert (
        adapter_paths[discovered_inputs.adapter_file is not None] == test_case.expected_adapter_path
    )
    assert discovered_inputs.project_config.name == "demo"
    assert discovered_inputs.project_config.adapter == "duckdb"
    assert discovered_inputs.local_config.target == "dev"


@pytest.mark.parametrize(
    "test_case",
    (
        DiscoveryLifecycleTestCase(
            description="declarations complete before python failure",
            expected_event_types=(
                "operation_started",
                "operation_started",
                "operation_started",
                "operation_completed",
                "operation_started",
                "operation_failed",
                "operation_failed",
                "operation_failed",
            ),
            expected_operation_names=(
                "project_discovery",
                "discovery_project_assembly",
                "discovery_declaration_parse",
                "discovery_declaration_parse",
                "discovery_python_import",
                "discovery_python_import",
                "discovery_project_assembly",
                "project_discovery",
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_valid_sql_and_failing_python_import_when_discovering_then_phases_are_attributed(
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
    test_case: DiscoveryLifecycleTestCase,
) -> None:
    write_repo_files(
        tmp_path,
        base_repo_files()
        | {
            "sql/models/orders.sql": "MODEL ();\n\nSELECT 1 AS order_id\n",
            "python/nodes/tasks/broken.py": "import dependency_that_does_not_exist\n",
        },
    )
    events: list[LifecycleEvent] = []
    dispatcher: EventDispatcher = EventDispatcher()
    dispatcher.subscribe_lifecycle(subscriber=events.append, accepts_opaque=False)

    with dispatcher_scope(dispatcher):
        with pytest.raises(Exception, match="dependency_that_does_not_exist"):
            discover_project_inputs(project_dir=tmp_path)

    assert tuple(event.event_type for event in events) == test_case.expected_event_types
    assert tuple(str(event.payload["operation_name"]) for event in events) == (
        test_case.expected_operation_names
    )


@pytest.mark.parametrize(
    "test_case",
    (
        DiscoveryRelevantCountTestCase(
            description="ignored siblings are not traversed or counted",
            expected_item_count=1,
            unexpected_root_pattern="*",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_ignored_siblings_when_discovering_then_count_uses_relevant_collections_only(
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
    test_case: DiscoveryRelevantCountTestCase,
) -> None:
    write_repo_files(
        tmp_path,
        base_repo_files()
        | {
            "sql/models/orders.sql": "MODEL ();\n\nSELECT 1 AS order_id\n",
            ".git/objects/unrelated.sql": "not sqlbuild input\n",
            ".venv/cache/generated.sql": "not sqlbuild input\n",
        },
    )
    events: list[LifecycleEvent] = []
    dispatcher: EventDispatcher = EventDispatcher()
    dispatcher.subscribe_lifecycle(subscriber=events.append, accepts_opaque=False)

    with patch.object(Path, "rglob", autospec=True, side_effect=Path.rglob) as rglob:
        with dispatcher_scope(dispatcher):
            discover_project_inputs(project_dir=tmp_path)

    assert call(tmp_path, test_case.unexpected_root_pattern) not in rglob.call_args_list
    assert events[3].payload["operation_name"] == "discovery_declaration_parse"
    assert events[3].payload["metadata"] == {"item_count": test_case.expected_item_count}


@pytest.mark.parametrize(
    "test_case",
    (
        DiscoverFactoryValidationTestCase(
            description="generated managed source loader matches source",
            repo_files=base_repo_files()
            | {
                "sql/sources/raw.yml": "sources:\n  - name: raw_orders\n    managed: true\n",
                "python/nodes/loaders/generated/loaders.py": """
from sqlbuild.factories import factory
from sqlbuild.loaders import loader


@factory
def generated_loaders():
    @loader(name="raw_orders")
    def load(ctx):
        return [{"order_id": 1}]
    return load
""",
            },
            expected_loader_names=("raw_orders",),
        ),
        DiscoverFactoryValidationTestCase(
            description="generated asset dependencies validate",
            repo_files=base_repo_files()
            | {
                "python/nodes/factories/generated/assets.py": """
from sqlbuild.assets import asset
from sqlbuild.factories import factory
from sqlbuild.assets import asset


@factory
def generated_nodes():
    @asset(name="prepare_orders")
    def prepare(ctx):
        return None

    @asset(name="orders_export", depends_on=prepare)
    def export(ctx):
        return None

    return [prepare, export]
""",
                "python/nodes/factories/generated/__init__.py": "from .assets import generated_nodes\n",
            },
            expected_asset_names=("prepare_orders", "orders_export"),
        ),
        DiscoverFactoryValidationTestCase(
            description="single-kind factory validates in factories folder",
            repo_files=base_repo_files()
            | {
                "python/nodes/factories/generated_tasks/assets.py": """
from sqlbuild.factories import factory
from sqlbuild.assets import asset


@factory
def generated_tasks():
    @asset(name="prepare_orders")
    def prepare(ctx):
        return None

    return prepare
""",
            },
            expected_asset_names=("prepare_orders",),
        ),
        DiscoverFactoryValidationTestCase(
            description="factory returning its own module-level node registers it once",
            repo_files=base_repo_files()
            | {
                **node_module_files(
                    "python/nodes/factories/orders.py",
                    """
from sqlbuild.factories import factory
from sqlbuild.assets import asset


@asset
def orders(ctx):
    return None


@factory
def order_nodes():
    return orders
""",
                ),
            },
            expected_asset_names=("orders",),
        ),
        DiscoverFactoryValidationTestCase(
            description="factory binding its generated node to a module global registers it once",
            repo_files=base_repo_files()
            | {
                "python/nodes/factories/orders/assets.py": """
from sqlbuild.factories import factory
from sqlbuild.assets import asset


@factory
def order_nodes():
    global orders

    @asset
    def orders(ctx):
        return None

    return orders
""",
                "python/nodes/factories/orders/__init__.py": "from .assets import order_nodes\n",
            },
            expected_asset_names=("orders",),
        ),
        DiscoverFactoryValidationTestCase(
            description="factory returning an imported python module node registers it once",
            repo_files=base_repo_files()
            | {
                "python/nodes/a_factories/orders/assets.py": """
from python.nodes.tasks.orders.asset import prepare_orders
from sqlbuild.factories import factory
from sqlbuild.assets import asset


@factory
def order_nodes():
    @asset(name="publish_orders", depends_on=prepare_orders)
    def publish(ctx):
        return None
    return [prepare_orders, publish]
""",
                "python/nodes/tasks/orders/asset.py": """
from sqlbuild.assets import asset


@asset
def prepare_orders(ctx):
    return None
""",
            },
            expected_asset_names=("prepare_orders", "publish_orders"),
        ),
        DiscoverFactoryValidationTestCase(
            description="factory can import ordinary private helper module",
            repo_files=base_repo_files()
            | {
                "python/nodes/factories/orders/_helpers.py": "TASK_NAME = 'prepare_orders'\n",
                "python/nodes/factories/orders/generated/assets.py": """
from python.nodes.factories.orders._helpers import TASK_NAME
from sqlbuild.factories import factory
from sqlbuild.assets import asset


@factory
def generated_tasks():
    @asset(name=TASK_NAME)
    def prepare(ctx):
        return None

    return prepare
""",
            },
            expected_asset_names=("prepare_orders",),
        ),
        DiscoverFactoryValidationTestCase(
            description="generated check and asset may depend on a model and a seed",
            repo_files=base_repo_files()
            | {
                "python/nodes/factories/generated/factory.py": """
from sqlbuild.checks import check
from sqlbuild.factories import factory
from sqlbuild.refs import model, seed
from sqlbuild.assets import asset


@factory
def generated_nodes():
    @asset(name="export_countries", depends_on=seed("country_codes"))
    def export_countries(ctx):
        return None

    @check(name="check_orders", depends_on=[model("orders"), seed("country_codes")])
    def check_orders(ctx):
        return True

    return [export_countries, check_orders]
""",
                "python/nodes/factories/generated/__init__.py": "from .factory import generated_nodes\n",
            },
            expected_asset_names=("export_countries",),
            expected_check_names=("check_orders",),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_generated_factory_nodes_when_discovering_inputs_then_validates_expanded_nodes(
    test_case: DiscoverFactoryValidationTestCase,
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(tmp_path, test_case.repo_files)

    result: DiscoveredProjectInputs = discover_project_inputs(project_dir=tmp_path)

    assert (
        tuple(loader.name for loader in result.loader_functions) == test_case.expected_loader_names
    )
    assert tuple(asset.name for asset in result.asset_functions) == test_case.expected_asset_names
    assert tuple(check.name for check in result.check_functions) == test_case.expected_check_names


@pytest.mark.parametrize(
    "test_case",
    (
        ProjectPythonPathAcceptanceTestCase(
            description="undecorated helper modules under python root",
            repo_files={
                "python/nodes/_helpers.py": "REGION = 'emea'\n",
                "python/nodes/orders/__init__.py": "",
                "python/nodes/orders/utils.py": "def order_label(value):\n    return str(value)\n",
                "python/adapter.py": "ADAPTER = None\n",
            },
            expected_project_name="demo",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_supported_project_python_when_discovering_inputs_then_paths_are_accepted(
    test_case: ProjectPythonPathAcceptanceTestCase,
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(tmp_path, base_repo_files() | test_case.repo_files)

    result: DiscoveredProjectInputs = discover_project_inputs(project_dir=tmp_path)

    assert result.project_config.name == test_case.expected_project_name


@pytest.mark.parametrize(
    "test_case",
    (
        DiscoverProjectInputsErrorTestCase(
            description="raises when Python lives in removed tasks root",
            repo_files=base_repo_files() | {"tasks/orders.py": "VALUE = 1\n"},
            expected_error_fragment="'tasks/' is not part of a SQLBuild project",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when Python lives in removed assets root",
            repo_files=base_repo_files() | {"assets/orders.py": "VALUE = 1\n"},
            expected_error_fragment="'assets/' is not part of a SQLBuild project",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when Python lives in removed checks root",
            repo_files=base_repo_files() | {"checks/orders.py": "VALUE = 1\n"},
            expected_error_fragment="'checks/' is not part of a SQLBuild project",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when Python lives in removed loaders root",
            repo_files=base_repo_files() | {"loaders/orders.py": "VALUE = 1\n"},
            expected_error_fragment="'loaders/' is not part of a SQLBuild project",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when Python lives in removed factories root",
            repo_files=base_repo_files() | {"factories/orders.py": "VALUE = 1\n"},
            expected_error_fragment="'factories/' is not part of a SQLBuild project",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when Python lives in removed libs root",
            repo_files=base_repo_files() | {"libs/cleaning.py": "VALUE = 1\n"},
            expected_error_fragment="'libs/' is not part of a SQLBuild project",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when Python lives in removed dagster root",
            repo_files=base_repo_files() | {"dagster/definitions.py": "VALUE = 1\n"},
            expected_error_fragment="'dagster/' is not part of a SQLBuild project",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when Python lives in removed rivers_pipeline root",
            repo_files=base_repo_files() | {"rivers_pipeline/definitions.py": "VALUE = 1\n"},
            expected_error_fragment="'rivers_pipeline/' is not part of a SQLBuild project",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when Python lives in removed root definitions root",
            repo_files=base_repo_files() | {"definitions.py": "VALUE = 1\n"},
            expected_error_fragment="'definitions.py' is not part of a SQLBuild project",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when Python lives in removed event_exporters root",
            repo_files=base_repo_files()
            | {"event_exporters/publish.py": "def publish(event):\n    del event\n"},
            expected_error_fragment="'event_exporters/' is not part of a SQLBuild project",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_python_in_removed_root_when_discovering_inputs_then_d018_is_raised(
    test_case: DiscoverProjectInputsErrorTestCase,
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(tmp_path, test_case.repo_files)

    with pytest.raises(ProjectLayoutError) as error_info:
        discover_project_inputs(project_dir=tmp_path)

    assert error_info.value.code == "D018"
    assert test_case.expected_error_fragment in str(error_info.value)


@pytest.mark.parametrize(
    "test_case",
    (
        DiscoverProjectInputsErrorTestCase(
            description="unselected project target without connection among several",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
                    '[connections.local]\ndatabase = "demo.duckdb"\n\n'
                    '[connections.archive]\ndatabase = "archive.duckdb"\n\n'
                    '[targets.dev]\nconnection = "local"\nschema = "dev"\n\n'
                    '[targets.prod]\nschema = "prod"\n'
                )
            },
            expected_error_fragment=(
                "targets.prod does not set connection and several named connections "
                "are defined (archive, local)"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="local connection makes a project target ambiguous",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "duckdb"\n\n'
                    '[connections.local]\ndatabase = "demo.duckdb"\n\n'
                    '[targets.dev]\nschema = "dev"\n'
                ),
                "sqlbuild_local.toml": '[connections.scratch]\ndatabase = "scratch.duckdb"\n',
            },
            expected_error_fragment="several named connections are defined (local, scratch)",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_ambiguous_target_connection_when_discovering_then_config_error_is_raised(
    test_case: DiscoverProjectInputsErrorTestCase,
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(tmp_path, test_case.repo_files)

    with pytest.raises(ProjectConfigError) as error_info:
        discover_project_inputs(project_dir=tmp_path)

    assert error_info.value.code == "D001"
    assert test_case.expected_error_fragment in str(error_info.value)
    assert str(tmp_path / "sqlbuild_project.toml") in str(error_info.value)


@pytest.mark.parametrize(
    "test_case",
    (
        DiscoverProjectInputsErrorTestCase(
            description="a target names a source connection",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "duckdb"\n\n'
                    '[connections.local]\ndatabase = "demo.duckdb"\n\n'
                    '[connections.shop]\nkind = "http"\nbase_url = "https://shop.example"\n\n'
                    '[targets.dev]\nconnection = "shop"\nschema = "dev"\n'
                )
            },
            expected_error_fragment=(
                "target 'dev' uses connection 'shop' (http), which can't hold models; this "
                "project's targets need duckdb connections"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="a local override gives a target's connection another kind",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "duckdb"\n\n'
                    '[connections.local]\ndatabase = "demo.duckdb"\n\n'
                    '[targets.dev]\nconnection = "local"\nschema = "dev"\n'
                ),
                "sqlbuild_local.toml": '[connections.local]\nkind = "postgres"\n',
            },
            expected_error_fragment="target 'dev' uses connection 'local' (postgres)",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="an http setting on a warehouse connection",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "duckdb"\n\n'
                    '[connections.local]\ndatabase = "demo.duckdb"\nrate_limit = "10/s"\n\n'
                    '[targets.dev]\nconnection = "local"\nschema = "dev"\n'
                )
            },
            expected_error_fragment=(
                "connections.local: rate_limit is for http connections; a warehouse "
                "connection can't take it"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="a load_method on a warehouse whose SQLLoad session takes none",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "duckdb"\n\n'
                    '[connections.local]\ndatabase = "demo.duckdb"\n'
                    'load_method = { type = "local" }\n\n'
                    '[targets.dev]\nconnection = "local"\nschema = "dev"\n'
                )
            },
            expected_error_fragment=(
                "connections.local: load_method is only for motherduck and snowflake "
                "connections; SQLLoad picks each table's route on duckdb itself"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="a misspelt key on a target's Postgres connection",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "postgres"\n\n'
                    '[connections.pg]\nhost = "db"\ndbnmae = "shop"\n\n'
                    '[targets.dev]\nconnection = "pg"\nschema = "dev"\n'
                )
            },
            expected_error_fragment=(
                "connections.pg: dbnmae isn't a postgres connection key; check its spelling"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="a misspelt key on the connection of a project with no targets",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "postgres"\n\n'
                    '[connection]\nhost = "db"\ndbnmae = "shop"\n'
                )
            },
            expected_error_fragment=(
                "[connection]: dbnmae isn't a postgres connection key; check its spelling"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="a local file's connection adds a leftover key to a project with no targets",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "duckdb"\n\n[connection]\ndatabase = "shop.duckdb"\n'
                ),
                "sqlbuild_local.toml": '[connection]\npath = "mine.duckdb"\n',
            },
            expected_error_fragment="[connection]: path isn't a duckdb connection key",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="a misspelt key on a target's loader connection",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "postgres"\n\n'
                    '[connections.pg]\nhost = "db"\ndbname = "shop"\n\n'
                    '[connections.loader]\nhost = "db"\ndbname = "shop"\nsslmdoe = "require"\n\n'
                    '[targets.dev]\nconnection = "pg"\nloader_connection = "loader"\n'
                    'schema = "dev"\n'
                )
            },
            expected_error_fragment=(
                "connections.loader: sslmdoe isn't a postgres connection key; check its spelling"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="a key only SQLLoad's own projects use on a target's Postgres connection",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "postgres"\n\n'
                    '[connections.pg]\nhost = "db"\nssh = { host = "bastion" }\n\n'
                    '[targets.dev]\nconnection = "pg"\nschema = "dev"\n'
                )
            },
            expected_error_fragment=(
                "connections.pg: ssh is a postgres connection key only SQLLoad's own projects "
                "can use yet"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="an http setting on the top-level connection",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "duckdb"\n\n'
                    '[connection]\ndatabase = "demo.duckdb"\nheaders = { a = "b" }\n\n'
                    '[targets.dev]\nschema = "dev"\n'
                )
            },
            expected_error_fragment="the connection of target 'dev': headers is for http",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_target_connection_that_cant_hold_models_when_discovering_then_config_error_is_raised(
    test_case: DiscoverProjectInputsErrorTestCase,
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(tmp_path, test_case.repo_files)

    with pytest.raises(ProjectConfigError) as error_info:
        discover_project_inputs(project_dir=tmp_path)

    assert error_info.value.code == "D001"
    assert test_case.expected_error_fragment in str(error_info.value)
    assert str(tmp_path / "sqlbuild_project.toml") in str(error_info.value)


@pytest.mark.parametrize(
    "test_case",
    [
        LoadDiscoveryTestCase(
            description="a load fills the sources the file lists under its name",
            repo_files={"sqlbuild_project.toml": _SHOP_PROJECT, "sql/sources/shop.yml": _SHOP_LOAD},
            expected_loads=(("shop__orders", "shop"),),
        ),
        LoadDiscoveryTestCase(
            description="a model reading an unlisted table of a load makes a source it fills",
            repo_files={
                "sqlbuild_project.toml": _SHOP_PROJECT,
                "sql/sources/shop.yml": _SHOP_LOAD.replace(
                    "include: [public.orders]", "include: [public.orders, public.customers]"
                ),
                "sql/models/customer_ids.sql": _CUSTOMER_IDS_MODEL,
            },
            expected_loads=(("shop__orders", "shop"), ("shop__customers", "shop")),
        ),
        LoadDiscoveryTestCase(
            description="a commented-out reference makes no source",
            repo_files={
                "sqlbuild_project.toml": _SHOP_PROJECT,
                "sql/sources/shop.yml": _SHOP_LOAD,
                "sql/models/customer_ids.sql": _CUSTOMER_IDS_MODEL.replace(
                    'select id from __source("shop__customers")',
                    '-- __source("shop__customers")\nselect 1 as id',
                ),
            },
            expected_loads=(("shop__orders", "shop"),),
        ),
        LoadDiscoveryTestCase(
            description="each load of a loads list fills its own sources, listed or read",
            repo_files={
                "sqlbuild_project.toml": _SHOP_PROJECT,
                "sql/sources/shop.yml": _SHOP_LOADS,
                "sql/models/ticket_ids.sql": _TICKETS_MODEL,
            },
            expected_loads=(("shop__orders", "shop"), ("support__tickets", "support")),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_when_discovering_then_its_sources_name_it(
    test_case: LoadDiscoveryTestCase,
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(tmp_path, test_case.repo_files)

    discovered: DiscoveredProjectInputs = discover_project_inputs(project_dir=tmp_path)

    loads: tuple[tuple[str, str | None], ...] = tuple(
        (entry.name, entry.load) for entry in discovered.source_files[0].source_entries
    )
    assert loads == test_case.expected_loads, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        LoadErrorTestCase(
            description="SQLLoad refuses a setting, named at its line under load",
            repo_files={
                "sqlbuild_project.toml": _SHOP_PROJECT,
                "sql/sources/shop.yml": _SHOP_LOAD.replace("unique_key: id", "unique_keys: id"),
            },
            expected_error_class=SourceParseError,
            expected_error_fragment=(
                "shop.yml:9 load 'shop': unknown key \"unique_keys\" in "
                '[load.tables."public.orders"]'
            ),
        ),
        LoadErrorTestCase(
            description="a load can't read a warehouse connection",
            repo_files={
                "sqlbuild_project.toml": _SHOP_PROJECT,
                "sql/sources/shop.yml": _SHOP_LOAD.replace(
                    "connection: shop_db", "connection: local"
                ),
            },
            expected_error_class=SourceParseError,
            expected_error_fragment=(
                "shop.yml:4 load 'shop': connection 'local' sets no kind; loads and loaders read "
                "source connections"
            ),
        ),
        LoadErrorTestCase(
            description="a listed source the literal include doesn't load",
            repo_files={
                "sqlbuild_project.toml": _SHOP_PROJECT,
                "sql/sources/shop.yml": _SHOP_LOAD
                + "  - name: shop__carts\n    description: Carts\n",
            },
            expected_error_class=SourceParseError,
            expected_error_fragment=(
                "shop.yml:5 load 'shop': source 'shop__carts' matches no table the load 'shop' "
                "includes; its tables load into shop__orders"
            ),
        ),
        LoadErrorTestCase(
            description="a model reads a table the literal include doesn't load",
            repo_files={
                "sqlbuild_project.toml": _SHOP_PROJECT,
                "sql/sources/shop.yml": _SHOP_LOAD,
                "sql/models/customer_ids.sql": _CUSTOMER_IDS_MODEL,
            },
            expected_error_class=SourceParseError,
            expected_error_fragment=(
                "source 'shop__customers' matches no table the load 'shop' includes; its "
                "tables load into shop__orders"
            ),
        ),
        LoadErrorTestCase(
            description="SQLLoad refuses a shared default, named at its line for the load taking it",
            repo_files={
                "sqlbuild_project.toml": _SHOP_PROJECT,
                "sql/sources/shop.yml": _SHOP_LOADS.replace(
                    "  write_strategy: append\n", "  write_strategy: append\n  cursor_columns: id\n"
                ),
            },
            expected_error_class=SourceParseError,
            expected_error_fragment="shop.yml:5 load 'shop': unknown key \"cursor_columns\"",
        ),
        LoadErrorTestCase(
            description="SQLLoad refuses a listed load's own setting at its line",
            repo_files={
                "sqlbuild_project.toml": _SHOP_PROJECT,
                "sql/sources/shop.yml": _SHOP_LOADS.replace(
                    "    write_strategy: replace\n", "    write_strategy: replace\n    batch: 5\n"
                ),
            },
            expected_error_class=SourceParseError,
            expected_error_fragment="shop.yml:11 load 'support': unknown key \"batch\"",
        ),
        LoadErrorTestCase(
            description="two files declare one load",
            repo_files={
                "sqlbuild_project.toml": _SHOP_PROJECT,
                "sql/sources/shop.yml": _SHOP_LOAD,
                "sql/sources/shop_again.yml": "load:\n  name: shop\n  kind: postgres\n",
            },
            expected_error_class=DiscoveryConflictError,
            expected_error_fragment="Duplicate load 'shop' in sql/sources/shop.yml and sql/sources/shop_again.yml",
        ),
        LoadErrorTestCase(
            description="the project's warehouse can't hold loaded tables",
            repo_files={
                "sqlbuild_project.toml": _SHOP_PROJECT.replace(
                    'adapter = "duckdb"', 'adapter = "sqlite"'
                ),
                "sql/sources/shop.yml": _SHOP_LOAD,
            },
            expected_error_class=SourceParseError,
            expected_error_fragment="shop.yml load: loads and loaders can't write to sqlite yet",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_sqlload_refuses_when_discovering_then_its_file_and_line_are_named(
    test_case: LoadErrorTestCase,
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(tmp_path, test_case.repo_files)

    with pytest.raises(test_case.expected_error_class) as error_info:
        discover_project_inputs(project_dir=tmp_path)

    assert test_case.expected_error_fragment in str(error_info.value), test_case.description


@pytest.mark.parametrize(
    "test_case",
    (
        SourceConnectionErrorTestCase(
            description="an unknown setting on a project source connection",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "duckdb"\n\n'
                    '[connections.shop]\nkind = "http"\nbase_url = "https://shop.example"\n'
                    'rate_limt = "10/s"\n'
                )
            },
            expected_error_fragment="unknown field `rate_limt`, expected one of `base_url`",
            expected_file="sqlbuild_project.toml",
        ),
        SourceConnectionErrorTestCase(
            description="an unknown kind on a local source connection",
            repo_files={
                "sqlbuild_project.toml": 'name = "demo"\nadapter = "duckdb"\n',
                "sqlbuild_local.toml": '[connections.files]\nkind = "s4"\nbucket = "landing"\n',
            },
            expected_error_fragment="unknown variant `s4`, expected one of `snowflake`",
            expected_file="sqlbuild_local.toml",
        ),
        SourceConnectionErrorTestCase(
            description="a local override breaks a project source connection",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "duckdb"\n\n'
                    '[connections.erp]\nkind = "postgres"\nhost = "db"\nuser = "reader"\n'
                    'dbname = "erp"\n'
                ),
                "sqlbuild_local.toml": '[connections.erp]\nkeepalives_count = "${env:ERP_KEEPALIVES}"\n',
            },
            expected_error_fragment=(
                'invalid type: string "${env:ERP_KEEPALIVES}", expected u32\nin `connections.erp`'
            ),
            expected_file="sqlbuild_project.toml",
        ),
        SourceConnectionErrorTestCase(
            description="a local target's value breaks a project source connection",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "duckdb"\n\n'
                    '[connections.erp]\nkind = "postgres"\nhost = "db"\nuser = "reader"\n'
                    'dbname = "erp"\n\n[targets.dev]\nschema = "dev"\n'
                ),
                "sqlbuild_local.toml": '[targets.dev.connections.erp]\nkeepalives_count = "${env:ERP_KEEPALIVES}"\n',
            },
            expected_error_fragment=(
                '(target dev) invalid type: string "${env:ERP_KEEPALIVES}", expected u32'
            ),
            expected_file="sqlbuild_local.toml",
        ),
        SourceConnectionErrorTestCase(
            description="a Postgres source connection naming its database as database, not dbname",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "duckdb"\n\n'
                    '[connections.erp]\nkind = "postgres"\nhost = "db"\nuser = "reader"\n'
                    'database = "erp"\n'
                ),
            },
            expected_error_fragment="unknown field `database`, expected one of",
            expected_file="sqlbuild_project.toml",
        ),
        SourceConnectionErrorTestCase(
            description="a target's values for a connection that isn't a source connection",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "duckdb"\n\n[connections.local]\n'
                    'database = "demo.duckdb"\n\n[targets.dev]\nschema = "dev"\n\n'
                    '[targets.dev.connections.local]\ndatabase = "other.duckdb"\n'
                ),
            },
            expected_error_fragment=(
                "targets.dev.connections.local overrides no source connection"
            ),
            expected_file="sqlbuild_project.toml",
        ),
        SourceConnectionErrorTestCase(
            description="a target's values change a source connection's kind",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "duckdb"\n\n'
                    '[connections.files]\nkind = "s3"\nbucket = "landing"\n\n'
                    '[targets.dev]\nschema = "dev"\n'
                ),
                "sqlbuild_local.toml": '[targets.dev.connections.files]\nkind = "gcs"\n',
            },
            expected_error_fragment="targets.dev.connections.files sets `kind`",
            expected_file="sqlbuild_local.toml",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_invalid_source_connection_when_discovering_then_sqlloads_message_names_its_file(
    test_case: SourceConnectionErrorTestCase,
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(tmp_path, test_case.repo_files)

    with pytest.raises(ProjectConfigError) as error_info:
        discover_project_inputs(project_dir=tmp_path)

    assert error_info.value.code == "D001"
    assert test_case.expected_error_fragment in str(error_info.value)
    assert str(tmp_path / test_case.expected_file) in str(error_info.value)


@pytest.mark.parametrize(
    "test_case",
    (
        TemplatedSourceConnectionTestCase(
            description="a value whose variable is unset waits for the load to connect",
            settings='http_path = "${ENV:LAKE_HTTP_PATH}"\nvolume = "main.landing.files"\n',
            environment={},
            expected_error_fragment="",
        ),
        TemplatedSourceConnectionTestCase(
            description="values read from set variables are checked as they expand",
            settings='http_path = "${ENV:LAKE_HTTP_PATH}"\nvolume = "${ENV:LAKE_VOLUME}"\n',
            environment={
                "LAKE_HTTP_PATH": "/sql/1.0/warehouses/abc123",
                "LAKE_VOLUME": "main.landing.files",
            },
            expected_error_fragment="",
        ),
        TemplatedSourceConnectionTestCase(
            description="an invalid value read from a set variable fails naming its template",
            settings='http_path = "/sql/1.0/warehouses/abc123"\nvolume = "${ENV:LAKE_VOLUME}"\n',
            environment={"LAKE_VOLUME": "landing"},
            expected_error_fragment="(read from ${ENV:LAKE_VOLUME})",
        ),
        TemplatedSourceConnectionTestCase(
            description="an invalid literal beside an unset variable still fails",
            settings='http_path = "${ENV:LAKE_HTTP_PATH}"\nvolume = "landing"\n',
            environment={},
            expected_error_fragment="[connections.lake] volume",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_env_templated_source_connection_when_discovering_then_only_known_values_are_checked(
    test_case: TemplatedSourceConnectionTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    for name in ("LAKE_HTTP_PATH", "LAKE_VOLUME"):
        monkeypatch.delenv(name, raising=False)
    for name, value in test_case.environment.items():
        monkeypatch.setenv(name, value)
    write_repo_files(tmp_path, {"sqlbuild_project.toml": _LAKE_CONNECTION + test_case.settings})

    try:
        discover_project_inputs(project_dir=tmp_path)
        error_text = ""
    except ProjectConfigError as error:
        error_text = str(error)

    assert (error_text == "") == (test_case.expected_error_fragment == ""), error_text
    assert test_case.expected_error_fragment in error_text, error_text


@pytest.mark.parametrize(
    "test_case",
    (
        ConnectionRolesTestCase(
            description="the one-connection default skips a source connection",
            repo_files={
                "sqlbuild_project.toml": _WAREHOUSE_AND_SHOP + '[targets.dev]\nschema = "dev"\n'
            },
            expected_target_connection="local",
        ),
        ConnectionRolesTestCase(
            description="a connection a target names keeps SQLBuild's keys whatever its kind",
            repo_files={
                "sqlbuild_project.toml": (
                    _WAREHOUSE_AND_SHOP
                    + '[connections.archive]\nkind = "duckdb"\ndatabase = "archive.duckdb"\n'
                    'extensions = ["httpfs"]\n\n'
                    '[targets.dev]\nconnection = "archive"\nschema = "dev"\n'
                )
            },
            expected_target_connection="archive",
        ),
        ConnectionRolesTestCase(
            description="a target's Postgres connection keeps a libpq key SQLLoad can't use yet",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "demo"\nadapter = "postgres"\n\n'
                    '[connections.pg]\nhost = "db"\ndbname = "shop"\nkrbsrvname = "postgres"\n\n'
                    '[targets.dev]\nconnection = "pg"\nschema = "dev"\n'
                )
            },
            expected_target_connection="pg",
        ),
        ConnectionRolesTestCase(
            description="a connection Recall names is not a source connection",
            repo_files={
                "sqlbuild_project.toml": (
                    _WAREHOUSE_AND_SHOP
                    + '[connections.history]\nkind = "clickhouse"\nadapter = "clickhouse"\n'
                    'host = "ch"\ndatabase = "observability"\n\n'
                    '[recall]\nread_connection = "history"\n\n'
                    '[targets.dev]\nschema = "dev"\n'
                )
            },
            expected_target_connection="local",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_connections_by_use_when_discovering_then_sources_are_checked_and_targets_keep_theirs(
    test_case: ConnectionRolesTestCase,
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(tmp_path, test_case.repo_files)

    discovered: DiscoveredProjectInputs = discover_project_inputs(project_dir=tmp_path)
    target: TargetConfig = resolve_target_config(
        project_config=discovered.project_config,
        local_config=discovered.local_config,
        target_name="dev",
    )

    assert target.connection_name == test_case.expected_target_connection


@pytest.mark.parametrize(
    "test_case",
    (
        DiscoverProjectInputsErrorTestCase(
            description="non-project directory containing Python",
            repo_files={"application/main.py": "print('hello')\n"},
            expected_error_fragment="Project config not found",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_non_project_with_python_when_discovering_then_missing_config_error_takes_precedence(
    test_case: DiscoverProjectInputsErrorTestCase,
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(tmp_path, test_case.repo_files)

    with pytest.raises(ValueError, match=test_case.expected_error_fragment):
        discover_project_inputs(project_dir=tmp_path)


@pytest.mark.parametrize(
    "test_case",
    (
        DiscoverFactoryValidationTestCase(
            description="generated duplicate names fail validation",
            repo_files=base_repo_files()
            | {
                "python/nodes/tasks/generated/assets.py": """
from sqlbuild.factories import factory
from sqlbuild.assets import asset


def make_task():
    @asset(name="profile")
    def profile(ctx):
        return None
    return profile


@factory
def generated_tasks():
    return [make_task(), make_task()]
""",
                "python/nodes/tasks/generated/__init__.py": "from .assets import generated_tasks\n",
            },
            expected_error_fragment="Duplicate Python node found for 'profile'",
        ),
        DiscoverFactoryValidationTestCase(
            description="generated name colliding with top-level node fails validation",
            repo_files=base_repo_files()
            | {
                "python/nodes/tasks/top_level/asset.py": """
from sqlbuild.assets import asset


@asset(name="profile")
def top_level_profile(ctx):
    return None
""",
                "python/nodes/assets/generated/assets.py": """
from sqlbuild.assets import asset
from sqlbuild.factories import factory


@factory
def generated_assets():
    @asset(name="profile")
    def generated_profile(ctx):
        return None
    return generated_profile
""",
            },
            expected_error_fragment="Duplicate Python node found for 'profile'",
        ),
        DiscoverFactoryValidationTestCase(
            description="factory returning a distinct node named like a module node fails validation",
            repo_files=base_repo_files()
            | {
                "python/nodes/factories/orders/orders/asset.py": (
                    "from sqlbuild.factories import factory\n"
                    "from sqlbuild.assets import asset\n"
                    "\n"
                    "\n"
                    "@asset\n"
                    "def orders(ctx):\n"
                    "    return None\n"
                ),
                "python/nodes/factories/orders/order_nodes/assets.py": (
                    "from sqlbuild.factories import factory\n"
                    "from sqlbuild.assets import asset\n"
                    "\n"
                    "\n"
                    "@factory\n"
                    "def order_nodes():\n"
                    '    @asset(name="orders")\n'
                    "    def generated_orders(ctx):\n"
                    "        return None\n"
                    "    return generated_orders\n"
                ),
                "python/nodes/factories/orders/__init__.py": (
                    "from .orders.asset import orders\n"
                    "from .order_nodes.assets import order_nodes\n"
                ),
            },
            expected_error_fragment="Duplicate Python node found for 'orders'",
        ),
        DiscoverFactoryValidationTestCase(
            description="generated dependency cycle fails validation",
            repo_files=base_repo_files()
            | {
                **node_module_files(
                    "python/nodes/tasks/generated.py",
                    """
from sqlbuild.factories import factory
from sqlbuild.assets import asset


@factory
def generated_tasks():
    def first_body(ctx):
        return None
    def second_body(ctx):
        return None
    first = asset(name="first", depends_on=[])(first_body)
    second = asset(name="second", depends_on=[first])(second_body)
    first = asset(name="first", depends_on=[second])(first)
    return [first, second]
""",
                ),
            },
            expected_error_fragment="Python node dependency cycle detected",
        ),
        DiscoverFactoryValidationTestCase(
            description="generated loader SQL dependency fails validation",
            repo_files=base_repo_files()
            | {
                "python/nodes/loaders/generated/loaders.py": """
from sqlbuild.factories import factory
from sqlbuild.loaders import loader
from sqlbuild.refs import model


@factory
def generated_loaders():
    @loader(name="raw_orders", depends_on=[model("orders")])
    def raw_orders(ctx):
        return []
    return raw_orders
""",
            },
            expected_error_fragment="Loader 'raw_orders' depends on SQL resource 'orders'",
        ),
        DiscoverFactoryValidationTestCase(
            description="generated managed source loader mismatch fails validation",
            repo_files=base_repo_files()
            | {
                "sql/sources/raw.yml": "sources:\n  - name: raw_orders\n    managed: true\n",
                "python/nodes/loaders/generated/loaders.py": """
from sqlbuild.factories import factory
from sqlbuild.loaders import loader


@factory
def generated_loaders():
    @loader(name="load_orders")
    def load(ctx):
        return []
    return load
""",
            },
            expected_error_fragment="Managed source 'raw_orders' in sql/sources/raw.yml requires loader",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_invalid_generated_factory_nodes_when_discovering_inputs_then_raises(
    test_case: DiscoverFactoryValidationTestCase,
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(tmp_path, test_case.repo_files)

    with pytest.raises(ValueError, match=test_case.expected_error_fragment):
        discover_project_inputs(project_dir=tmp_path)


@pytest.mark.parametrize(
    "test_case",
    [
        DiscoverUniqueTestNameTestCase(
            description="parameterized cases share their test's unique name",
            repo_files=base_repo_files()
            | {
                "sql/models/marts/orders.sql": "MODEL ();\n\nselect 1\n",
                "tests/unit/order_status.sql": (
                    "TEST (parameters (status string), cases "
                    '(open_case (status "open"), closed_case (status "closed")));\nSELECT 1\n'
                ),
            },
            expected_test_block_names=(None,),
            expected_case_names=("open_case", "closed_case"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_parameterized_test_when_discovering_inputs_then_cases_are_not_duplicate_names(
    test_case: DiscoverUniqueTestNameTestCase,
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(tmp_path, test_case.repo_files)

    discovered: DiscoveredProjectInputs = discover_project_inputs(project_dir=tmp_path)

    blocks: tuple[DiscoveredSqlTestBlock, ...] = discovered.test_files[0].blocks
    assert tuple(block.name for block in blocks) == test_case.expected_test_block_names
    assert tuple(case.name for case in blocks[0].cases) == test_case.expected_case_names


@pytest.mark.parametrize(
    "test_case",
    [
        DiscoverProjectInputsErrorTestCase(
            description="raises when Python lives outside a supported project root",
            repo_files=base_repo_files()
            | {"sql/models/measurements.py": "def build_cases(): return []\n"},
            expected_error_fragment=(
                "Unsupported project Python path\\(s\\): sql/models/measurements.py"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises on duplicate source names across files",
            repo_files=base_repo_files()
            | {
                "sql/sources/raw_orders.yml": """
sources:
  - name: raw_orders
    schema: public
    table: orders
""".strip()
                + "\n",
                "sql/sources/raw_orders_duplicate.yml": """
sources:
  - name: raw_orders
    schema: public
    table: orders_backup
""".strip()
                + "\n",
            },
            expected_error_fragment="Duplicate source declaration found for 'raw_orders'",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises on schema yml model metadata",
            repo_files=base_repo_files()
            | {
                "sql/models/staging/schema.yml": """
models:
  - name: stg_orders
""".strip()
                + "\n",
            },
            expected_error_fragment="model metadata must live in the model file MODEL",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises on duplicate schema seed names across files",
            repo_files=base_repo_files()
            | {
                "sql/seeds/a.yml": """
seeds:
  - name: country_codes
    columns:
      - name: country_code
        type: VARCHAR
""".strip()
                + "\n",
                "sql/seeds/b.yml": """
seeds:
  - name: country_codes
    columns:
      - name: country_code
        type: VARCHAR
""".strip()
                + "\n",
            },
            expected_error_fragment="Duplicate seed declaration found for 'country_codes'",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises on duplicate model file names across directories",
            repo_files=base_repo_files()
            | {
                "sql/models/staging/orders.sql": "MODEL ();\n\nselect 1\n",
                "sql/models/marts/orders.sql": "MODEL ();\n\nselect 1\n",
            },
            expected_error_fragment="Duplicate model file name found for 'orders'",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises on duplicate scenario file names across directories",
            repo_files=base_repo_files()
            | {
                "tests/scenarios/revenue/customer_refund.sql": "SCENARIO ();\nSELECT 1\n",
                "tests/scenarios/support/customer_refund.sql": "SCENARIO ();\nSELECT 1\n",
            },
            expected_error_fragment="Duplicate scenario file name found for 'customer_refund'",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when a unit test and a model share a name",
            repo_files=base_repo_files()
            | {
                "sql/models/marts/orders.sql": "MODEL ();\n\nselect 1\n",
                "tests/unit/orders.sql": "TEST ();\nSELECT 1\n",
            },
            expected_error_fragment=(
                "Project resource name 'orders' is declared as both model in "
                "sql/models/marts/orders.sql and unit test in tests/unit/orders.sql; .*unit test, "
                "scenario, job, job group, sensor, and calendar names must be globally unique"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when a scenario and a source share a name",
            repo_files=base_repo_files()
            | {
                "sql/sources/raw.yml": (
                    "sources:\n  - name: raw_orders\n    schema: public\n    table: orders\n"
                ),
                "tests/scenarios/raw_orders.sql": "SCENARIO ();\nSELECT 1\n",
            },
            expected_error_fragment=(
                "Project resource name 'raw_orders' is declared as both source in "
                "sql/sources/raw.yml and scenario in tests/scenarios/raw_orders.sql"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when a named unit test and a scenario share a name",
            repo_files=base_repo_files()
            | {
                "tests/scenarios/order_refunds.sql": "SCENARIO ();\nSELECT 1\n",
                "tests/unit/refunds.sql": 'TEST (name "order_refunds");\nSELECT 1\n',
            },
            expected_error_fragment=(
                "Project resource name 'order_refunds' is declared as both scenario in "
                "tests/scenarios/order_refunds.sql and unit test in tests/unit/refunds.sql"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when model and source names collide",
            repo_files=base_repo_files()
            | {
                "sql/models/staging/orders.sql": "MODEL ();\n\nselect 1\n",
                "sql/sources/raw.yml": """
sources:
  - name: orders
    table: orders
""".strip()
                + "\n",
            },
            expected_error_fragment="Logical relation name 'orders' is declared as both model",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when source and seed names collide",
            repo_files=base_repo_files()
            | {
                "sql/sources/raw.yml": """
sources:
  - name: country_codes
    table: country_codes
""".strip()
                + "\n",
                "sql/seeds/schema.yml": """
seeds:
  - name: country_codes
    columns:
      - name: country_code
        type: VARCHAR
""".strip()
                + "\n",
            },
            expected_error_fragment="Logical relation name 'country_codes' is declared as both source",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when a source references an unknown loader",
            repo_files=base_repo_files()
            | {
                "sql/sources/raw.yml": """
sources:
  - name: raw_orders
    managed: true
""".strip()
                + "\n",
            },
            expected_error_fragment="Managed source 'raw_orders' in sql/sources/raw.yml requires loader",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when loader names are duplicated",
            repo_files=base_repo_files()
            | {
                "python/nodes/loaders/a/loader.py": """
from sqlbuild.loaders import loader

@loader
def raw_orders(ctx):
    return []
""",
                "python/nodes/loaders/b/loader.py": """
from sqlbuild.loaders import loader

@loader
def raw_orders(ctx):
    return []
""",
            },
            expected_error_fragment="Duplicate source loader found for 'raw_orders'",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when explicit loader names are duplicated",
            repo_files=base_repo_files()
            | {
                "python/nodes/loaders/a/loader.py": """
from sqlbuild.loaders import loader

@loader(name="raw_orders")
def load_a(ctx):
    return []
""",
                "python/nodes/loaders/b/loader.py": """
from sqlbuild.loaders import loader

@loader(name="raw_orders")
def load_b(ctx):
    return []
""",
            },
            expected_error_fragment="Duplicate source loader found for 'raw_orders'",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when unmanaged source name collides with loader name",
            repo_files=base_repo_files()
            | {
                "sql/sources/raw.yml": """
sources:
  - name: fetch_orders
    table: fetch_orders
""".strip()
                + "\n",
                "python/nodes/loaders/raw_orders/loader.py": """
from sqlbuild.loaders import loader

@loader
def fetch_orders(ctx):
    return []
""",
            },
            expected_error_fragment="Source 'fetch_orders' in sql/sources/raw.yml conflicts with loader",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when unmanaged source name collides with terminal loader name",
            repo_files=base_repo_files()
            | {
                "sql/sources/raw.yml": """
sources:
  - name: raw_orders
    table: raw_orders
""".strip()
                + "\n",
                "python/nodes/loaders/raw_orders/loader.py": """
from sqlbuild.loaders import loader

@loader
def raw_orders(ctx):
    return []
""",
            },
            expected_error_fragment="Source 'raw_orders' in sql/sources/raw.yml conflicts with loader",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when loader dependency is not decorated",
            repo_files=base_repo_files()
            | {
                "python/nodes/loaders/events/loader.py": """
from sqlbuild.loaders import loader

def fetch_events(ctx):
    return []

@loader(depends_on=[fetch_events])
def enriched_events(ctx):
    return []
""",
            },
            expected_error_fragment="Loader 'enriched_events' depends on an unknown loader",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when loader dependencies contain a cycle",
            repo_files=base_repo_files()
            | {
                "python/nodes/loaders/events/loaders.py": """
from sqlbuild.factories import factory
from sqlbuild.loaders import loader


@factory
def event_loaders():
    def fetch_events(ctx):
        return []

    @loader(depends_on=[fetch_events])
    def enriched_events(ctx):
        return []

    return [loader(depends_on=[enriched_events])(fetch_events), enriched_events]
""",
            },
            expected_error_fragment="Loader dependency cycle detected",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="a source a loader fills can't set its write strategy",
            repo_files=base_repo_files()
            | {
                "sql/sources/raw.yml": "sources:\n  - name: raw_orders\n    managed: true\n    write_strategy: append\n",
                "python/nodes/loaders/raw_orders/loader.py": (
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader\n"
                    "def raw_orders(ctx):\n    return []\n"
                ),
            },
            expected_error_fragment="is filled by @loader 'raw_orders', so it can't set write_strategy; set write_strategy= on @loader",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="on_schema_change takes one of SQLLoad's policies",
            repo_files=base_repo_files()
            | {
                "sql/sources/raw.yml": (
                    "sources:\n  - name: raw_orders\n    managed: true\n"
                    "    on_schema_change: sync_all_columns\n"
                ),
                "python/nodes/loaders/raw_orders/loader.py": (
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader(write_strategy='append')\n"
                    "def raw_orders(ctx):\n    return []\n"
                ),
            },
            expected_error_fragment=(
                "'on_schema_change' must be one of: append_new_columns, ignore, fail"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="a source nothing fills can't set on_schema_change",
            repo_files=base_repo_files()
            | {
                "sql/sources/raw.yml": (
                    "sources:\n  - name: raw_orders\n    on_schema_change: fail\n"
                ),
            },
            expected_error_fragment=(
                "source 'raw_orders' can't set on_schema_change; it says how the load or "
                "@loader that fills a source meets new and missing columns, and nothing fills "
                "this one"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="a terminal loader can't declare the source's columns",
            repo_files=base_repo_files()
            | {
                "sql/sources/raw.yml": "sources:\n  - name: raw_orders\n    managed: true\n",
                "python/nodes/loaders/raw_orders/loader.py": (
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader(columns=[{'name': 'id', 'type': 'BIGINT'}])\n"
                    "def raw_orders(ctx):\n    return []\n"
                ),
            },
            expected_error_fragment="Source 'raw_orders' references loader 'raw_orders', which sets destination or columns",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="SQLLoad refuses an option it doesn't know",
            repo_files=base_repo_files()
            | {
                "sql/sources/raw.yml": "sources:\n  - name: raw_orders\n    managed: true\n",
                "python/nodes/loaders/raw_orders/loader.py": (
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader(cursor_colum='id')\n"
                    "def raw_orders(ctx):\n    return []\n"
                ),
            },
            expected_error_fragment="@loader 'raw_orders': unknown key \"cursor_colum\"",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="the retired table write strategy is refused",
            repo_files=base_repo_files()
            | {
                "sql/sources/raw.yml": "sources:\n  - name: raw_orders\n    managed: true\n",
                "python/nodes/loaders/raw_orders/loader.py": (
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader(write_strategy='table')\n"
                    "def raw_orders(ctx):\n    return []\n"
                ),
            },
            expected_error_fragment=(
                "@loader 'raw_orders': unknown variant `table`, expected one of `append`, `merge`"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when task and asset names are duplicated",
            repo_files=base_repo_files()
            | {
                "python/nodes/tasks/export_customers/asset.py": """
from sqlbuild.assets import asset

@asset
def export_customers(ctx):
    return None
""",
                "python/nodes/assets/export_customers/asset.py": """
from sqlbuild.assets import asset

@asset
def export_customers(ctx):
    return None
""",
            },
            expected_error_fragment="Duplicate Python node found for 'export_customers'",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when check name collides with task name",
            repo_files=base_repo_files()
            | {
                "python/nodes/tasks/export_customers/asset.py": """
from sqlbuild.assets import asset

@asset
def export_customers(ctx):
    return None
""",
                "python/nodes/checks/export_customers/checks.py": """
from sqlbuild.checks import check
from python.nodes.tasks.export_customers.asset import export_customers

@check(depends_on=export_customers, name="export_customers")
def export_customers_check(ctx):
    return True
""",
            },
            expected_error_fragment="Duplicate Python node found for 'export_customers'",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when model name collides with task name",
            repo_files=base_repo_files()
            | {
                "sql/models/marts/export_customers.sql": "MODEL ();\n\nselect 1\n",
                "python/nodes/tasks/export_customers/asset.py": """
from sqlbuild.assets import asset

@asset
def export_customers(ctx):
    return None
""",
            },
            expected_error_fragment=(
                "Project resource name 'export_customers' is declared as both model"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when seed name collides with asset name",
            repo_files=base_repo_files()
            | {
                "sql/seeds/schema.yml": """
seeds:
  - name: export_customers
    columns:
      - name: customer_id
        type: BIGINT
""".strip()
                + "\n",
                "sql/seeds/export_customers.csv": "customer_id\n1\n",
                "python/nodes/assets/export_customers/asset.py": """
from sqlbuild.assets import asset

@asset
def export_customers(ctx):
    return None
""",
            },
            expected_error_fragment=(
                "Project resource name 'export_customers' is declared as both seed"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when source name collides with check name",
            repo_files=base_repo_files()
            | {
                "sql/sources/raw.yml": """
sources:
  - name: export_customers_exists
    table: export_customers_exists
""".strip()
                + "\n",
                "python/nodes/tasks/export_customers/asset.py": """
from sqlbuild.assets import asset

@asset
def export_customers(ctx):
    return None
""",
                "python/nodes/checks/export_customers/checks.py": """
from sqlbuild.checks import check
from python.nodes.tasks.export_customers.asset import export_customers

@check(depends_on=export_customers)
def export_customers_exists(ctx):
    return True
""",
            },
            expected_error_fragment=(
                "Project resource name 'export_customers_exists' is declared as both source"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when sql function name collides with python function name",
            repo_files=base_repo_files()
            | {
                "sql/functions/sql/is_large_order.sql": """
FUNCTION (
  arguments (amount INTEGER),
  returns BOOLEAN,
);

amount > 100
""".strip()
                + "\n",
                "sql/functions/python/is_large_order.py": """
from sqlbuild.functions import udf

@udf(arguments={"amount": "INTEGER"}, returns="BOOLEAN", runtime_version="3.11")
def main(amount):
    return amount > 100
""".strip()
                + "\n",
            },
            expected_error_fragment=(
                "Project resource name 'is_large_order' is declared as both function"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when function name collides with loader name",
            repo_files=base_repo_files()
            | {
                "sql/functions/sql/fetch_orders.sql": """
FUNCTION (
  arguments (amount INTEGER),
  returns BOOLEAN,
);

amount > 100
""".strip()
                + "\n",
                "python/nodes/loaders/fetch_orders/loader.py": """
from sqlbuild.loaders import loader

@loader
def fetch_orders(ctx):
    return []
""",
            },
            expected_error_fragment=(
                "Project resource name 'fetch_orders' is declared as both function"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when SQL hook name collides with model name",
            repo_files=base_repo_files()
            | {
                "sql/models/notify.sql": "MODEL ();\n\nSELECT 1\n",
                "sql/hooks/sql/notify.sql": "HOOK ();\n\nSELECT 1\n",
            },
            expected_error_fragment=(
                "Project resource name 'notify' is declared as both model in sql/models/notify.sql "
                "and sql hook in sql/hooks/sql/notify.sql"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when Python hook name collides with provider name",
            repo_files=base_repo_files()
            | {
                "python/providers/marker.py": """
from sqlbuild.providers import Provider

class MarkerProvider(Provider):
    pass
""",
                "sql/hooks/python/marker.py": """
from sqlbuild.hooks import hook

@hook(name="marker_provider")
def marker(ctx):
    return None
""",
            },
            expected_error_fragment=(
                "Project resource name 'marker_provider' is declared as both provider"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when SQL and Python hook names collide",
            repo_files=base_repo_files()
            | {
                "sql/hooks/sql/notify.sql": "HOOK ();\n\nSELECT 1\n",
                "sql/hooks/python/notify.py": """
from sqlbuild.hooks import hook

@hook
def notify(ctx):
    return None
""",
            },
            expected_error_fragment=(
                "Project resource name 'notify' is declared as both sql hook in "
                "sql/hooks/sql/notify.sql and python hook in sql/hooks/python/notify.py"
            ),
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when task dependency is not decorated",
            repo_files=base_repo_files()
            | {
                "python/nodes/tasks/windows/asset.py": """
from sqlbuild.assets import asset

def fetch_window(ctx):
    return None

@asset(depends_on=fetch_window)
def export_window(ctx):
    return None
""",
            },
            expected_error_fragment="Python node 'export_window' depends on an unknown Python node",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when task and asset dependencies contain a cycle",
            repo_files=base_repo_files()
            | {
                "python/nodes/tasks/windows/assets.py": """
from sqlbuild.assets import asset
from sqlbuild.factories import factory


@factory
def window_assets():
    def fetch_window(ctx):
        return None

    @asset(depends_on=fetch_window)
    def enrich_window(ctx):
        return None

    return [asset(depends_on=enrich_window)(fetch_window), enrich_window]
""",
            },
            expected_error_fragment="Python node dependency cycle detected",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when check dependency is not decorated",
            repo_files=base_repo_files()
            | {
                "python/nodes/checks/exports/checks.py": """
from sqlbuild.checks import check

def export_customers(ctx):
    return None

@check(depends_on=export_customers)
def export_customers_exists(ctx):
    return True
""",
            },
            expected_error_fragment="Check 'export_customers_exists' depends on an unknown Python node",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when loader declares SQL model dependency",
            repo_files=base_repo_files()
            | {
                "python/nodes/loaders/orders/loader.py": """
from sqlbuild.loaders import loader
from sqlbuild.refs import model

@loader(depends_on=[model('stg_orders')])
def load_orders(ctx):
    return []
""",
            },
            expected_error_fragment="Loader 'load_orders' depends on SQL resource 'stg_orders'",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when check depends on check",
            repo_files=base_repo_files()
            | {
                "python/nodes/assets/exports/asset.py": """
from sqlbuild.assets import asset

@asset
def export_customers(ctx):
    return None
""",
                "python/nodes/checks/exports/checks.py": """
from sqlbuild.checks import check
from python.nodes.assets.exports.asset import export_customers

@check(depends_on=export_customers)
def export_customers_exists(ctx):
    return True

@check(depends_on=export_customers_exists)
def export_customers_recent(ctx):
    return True
""",
            },
            expected_error_fragment="Check 'export_customers_recent' depends on another check",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when seeds are declared outside seeds directory",
            repo_files=base_repo_files()
            | {
                "sql/models/schema.yml": """
seeds:
  - name: country_codes
    columns:
      - name: country_code
        type: VARCHAR
""".strip()
                + "\n",
            },
            expected_error_fragment="seed declarations must live under sql/seeds/",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when a seed declaration uses yaml extension",
            repo_files=base_repo_files()
            | {
                "sql/seeds/lookups.yaml": "seeds: []\n",
            },
            expected_error_fragment=r"\.yaml is not supported",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when seed csv basenames are duplicated",
            repo_files=base_repo_files()
            | {
                "sql/seeds/a/country_codes.csv": "country_code\nUS\n",
                "sql/seeds/b/country_codes.csv": "country_code\nCA\n",
                "sql/seeds/lookups.yml": """
seeds:
  - name: country_codes
    columns:
      - name: country_code
        type: VARCHAR
""".strip()
                + "\n",
            },
            expected_error_fragment="Duplicate seed CSV name 'country_codes' found",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when a declared seed has no matching csv file",
            repo_files=base_repo_files()
            | {
                "sql/seeds/schema.yml": """
seeds:
  - name: country_codes
    columns:
      - name: country_code
        type: VARCHAR
""".strip()
                + "\n",
            },
            expected_error_fragment="has no matching CSV file under sql/seeds/",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when a seed csv has no matching declaration",
            repo_files=base_repo_files()
            | {
                "sql/seeds/country_codes.csv": "country_code\nUS\n",
            },
            expected_error_fragment="has no matching declaration for seed 'country_codes'",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when a seed csv header does not match declared columns",
            repo_files=base_repo_files()
            | {
                "sql/seeds/schema.yml": """
seeds:
  - name: country_codes
    columns:
      - name: country_code
        type: VARCHAR
      - name: country_name
        type: VARCHAR
""".strip()
                + "\n",
                "sql/seeds/country_codes.csv": "country_name,country_code\nUS,United States\n",
            },
            expected_error_fragment="does not match declared seed columns",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when a seed csv has duplicate header columns",
            repo_files=base_repo_files()
            | {
                "sql/seeds/schema.yml": """
seeds:
  - name: country_codes
    columns:
      - name: country_code
        type: VARCHAR
      - name: country_name
        type: VARCHAR
""".strip()
                + "\n",
                "sql/seeds/country_codes.csv": "country_code,country_code\nUS,United States\n",
            },
            expected_error_fragment="contains duplicate CSV header column 'country_code'",
        ),
        DiscoverProjectInputsErrorTestCase(
            description="raises when path defaults match no model paths",
            repo_files=base_repo_files()
            | {
                "sqlbuild_project.toml": """
name = "demo"
adapter = "duckdb"

[path_defaults.stagingg]
schema = "staging"
""".strip()
                + "\n",
                "sql/models/staging/orders.sql": "MODEL ();\n\nselect 1\n",
            },
            expected_error_fragment=r"path_defaults\['stagingg'\] does not match any model paths",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_discovery_conflicts_when_discovering_inputs_then_it_raises_clear_errors(
    test_case: DiscoverProjectInputsErrorTestCase,
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(tmp_path, test_case.repo_files)

    with pytest.raises(ValueError, match=test_case.expected_error_fragment):
        discover_project_inputs(project_dir=tmp_path)


@pytest.mark.parametrize(
    "test_case",
    [
        LoaderSettingsTestCase(
            description="a merge on a key, reading from a cursor",
            decorator="@loader(write_strategy='merge', unique_key='id', cursor_column='updated_at')",
            expected_entry=(SourceWriteStrategy.MERGE, "updated_at", ("id",)),
        ),
        LoaderSettingsTestCase(
            description="SQLLoad's replace is the table strategy",
            decorator="@loader(write_strategy='replace')",
            expected_entry=(SourceWriteStrategy.TABLE, None, ()),
        ),
        LoaderSettingsTestCase(
            description="a loader with no options leaves them unset",
            decorator="@loader",
            expected_entry=(None, None, ()),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_loader_options_when_discovering_then_the_source_it_fills_has_them(
    test_case: LoaderSettingsTestCase,
    tmp_path: Path,
    write_repo_files: Callable[[Path, dict[str, str]], None],
) -> None:
    write_repo_files(
        tmp_path,
        base_repo_files()
        | {
            "sql/sources/raw.yml": "sources:\n  - name: raw_orders\n    managed: true\n",
            "python/nodes/loaders/raw_orders/loader.py": (
                "from sqlbuild.loaders import loader\n\n"
                f"{test_case.decorator}\n"
                "def raw_orders(ctx):\n    return []\n"
            ),
        },
    )

    discovered: DiscoveredProjectInputs = discover_project_inputs(project_dir=tmp_path)

    entry: SourceEntry = named_source_entry(discovered, name="raw_orders")
    assert (entry.write_strategy, entry.cursor_column, entry.unique_key) == test_case.expected_entry
