"""Every type a public signature names imports from a public sqlbuild module; ty checks this file."""

import pytest

from sqlbuild.assets import (
    AssetDefinition,
    ColumnLineageRef,
    NodeResultEnvelope,
    PythonNodeResult,
)
from sqlbuild.audits import AuditFactoryDefinition, get_audit_factory_definition
from sqlbuild.checks import CheckDefinition, PythonCheckSeverity
from sqlbuild.discovery import DiscoverDefinition, get_discover_definition
from sqlbuild.event_sinks import (
    CommandOutputContext,
    EventExportSeverity,
    command_output_context,
)
from sqlbuild.factories import FactoryDefinition, get_factory_definition
from sqlbuild.hooks import HookPhase
from sqlbuild.loaders import LoaderResult, SourceColumnEntry, SourceWriteStrategy
from sqlbuild.observability import NodeLogger
from sqlbuild.providers import ProviderContainer, ProviderSession
from sqlbuild.refs import NodeSetRef, ResourceRef, SqlResourceRef, model
from sqlbuild.retries import RetryPolicy
from tests.unit.src.sqlbuild.python_nodes.decorators._test_types import PublicTypeTestCase
from tests.unit.src.sqlbuild.python_nodes.decorators.helpers import (
    order_assets,
    order_audits,
    order_regions,
    order_totals_definition,
    orders_present_definition,
)


@pytest.mark.parametrize(
    "test_case",
    [
        PublicTypeTestCase(
            description="asset definition",
            read=order_totals_definition,
            expected_type=AssetDefinition,
        ),
        PublicTypeTestCase(
            description="asset column lineage",
            read=lambda: (order_totals_definition().column_lineage or {})["order_id"][0],
            expected_type=ColumnLineageRef,
        ),
        PublicTypeTestCase(
            description="asset retry policy",
            read=lambda: order_totals_definition().retry,
            expected_type=RetryPolicy,
        ),
        PublicTypeTestCase(
            description="check definition",
            read=orders_present_definition,
            expected_type=CheckDefinition,
        ),
        PublicTypeTestCase(
            description="check severity",
            read=lambda: orders_present_definition().severity,
            expected_type=PythonCheckSeverity,
        ),
        PublicTypeTestCase(
            description="check job dependency",
            read=lambda: orders_present_definition().depends_on[0],
            expected_type=NodeSetRef,
        ),
        PublicTypeTestCase(
            description="discover definition",
            read=lambda: get_discover_definition(order_regions),
            expected_type=DiscoverDefinition,
        ),
        PublicTypeTestCase(
            description="factory definition",
            read=lambda: get_factory_definition(order_assets),
            expected_type=FactoryDefinition,
        ),
        PublicTypeTestCase(
            description="audit factory definition",
            read=lambda: get_audit_factory_definition(order_audits),
            expected_type=AuditFactoryDefinition,
        ),
        PublicTypeTestCase(
            description="model reference",
            read=lambda: model("orders"),
            expected_type=SqlResourceRef,
        ),
        PublicTypeTestCase(
            description="model reference base",
            read=lambda: model("orders"),
            expected_type=ResourceRef,
        ),
        PublicTypeTestCase(
            description="loader column entry",
            read=lambda: SourceColumnEntry(name="order_id", type="BIGINT"),
            expected_type=SourceColumnEntry,
        ),
        PublicTypeTestCase(
            description="loader write strategy",
            read=lambda: SourceWriteStrategy("append"),
            expected_type=SourceWriteStrategy,
        ),
        PublicTypeTestCase(
            description="command output context",
            read=lambda: command_output_context(external_context={}),
            expected_type=CommandOutputContext,
        ),
        PublicTypeTestCase(
            description="provider container",
            read=lambda: ProviderContainer,
            expected_type=type,
        ),
        PublicTypeTestCase(
            description="asset definition column",
            read=lambda: order_totals_definition().columns[0],
            expected_type=SourceColumnEntry,
        ),
        PublicTypeTestCase(
            description="asset result a context returns",
            read=lambda: PythonNodeResult(payload=3),
            expected_type=PythonNodeResult,
        ),
        PublicTypeTestCase(
            description="loader result a context returns",
            read=lambda: LoaderResult(payload=3),
            expected_type=LoaderResult,
        ),
        PublicTypeTestCase(
            description="hook phase a context names",
            read=lambda: HookPhase("pre_hooks"),
            expected_type=HookPhase,
        ),
        PublicTypeTestCase(
            description="lifecycle sink severity",
            read=lambda: EventExportSeverity("info"),
            expected_type=EventExportSeverity,
        ),
        PublicTypeTestCase(
            description="context types users annotate with",
            read=lambda: (NodeLogger, NodeResultEnvelope, ProviderSession)[0],
            expected_type=type,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_public_signature_type_when_reading_it_then_sqlbuild_exports_it(
    test_case: PublicTypeTestCase,
) -> None:
    assert isinstance(test_case.read(), test_case.expected_type)
