"""SQLBuild's diagnostic host keeps its own names on DagNet's shared bindings."""

from __future__ import annotations

import pytest
from dagnet.diagnostics.models import DiagnosticHost

from sqlbuild import _native
from sqlbuild.diagnostics.main._host import diagnostic_host
from tests.unit.src.sqlbuild.diagnostics.main._test_types import (
    InternalLoggerTestCase,
    SharedClassModuleTestCase,
    SqlRecordNamesTestCase,
    UnknownKeywordTestCase,
)
from tests.unit.src.sqlbuild.diagnostics.main.helpers import log_record


@pytest.mark.parametrize(
    "test_case",
    [
        InternalLoggerTestCase(
            description="root logger is internal",
            logger_name="sqlbuild",
            expected_internal=True,
        ),
        InternalLoggerTestCase(
            description="child logger is internal",
            logger_name="sqlbuild.sql",
            expected_internal=True,
        ),
        InternalLoggerTestCase(
            description="engine recovery logger is internal",
            logger_name="dagnet.execution",
            expected_internal=True,
        ),
        InternalLoggerTestCase(
            description="engine recovery child is third party",
            logger_name="dagnet.execution.child",
            expected_internal=False,
        ),
        InternalLoggerTestCase(
            description="engine root is third party",
            logger_name="dagnet",
            expected_internal=False,
        ),
        InternalLoggerTestCase(
            description="name sharing the prefix without a dot is third party",
            logger_name="sqlbuildx",
            expected_internal=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_logger_name_when_routing_internal_only_then_admits_exactly_internal_loggers(
    test_case: InternalLoggerTestCase,
) -> None:
    host: DiagnosticHost = diagnostic_host()

    routed: dict[str, object] | None = host.route_record(
        record=log_record(test_case.logger_name),
        internal_only=True,
        allow_internal=True,
        include_sql_text=False,
    )

    assert (routed is not None) == test_case.expected_internal


@pytest.mark.parametrize(
    "test_case",
    [
        UnknownKeywordTestCase(
            description="SQL record refuses an unknown keyword",
            function_name="sql_log_record",
            arguments={
                "context": None,
                "identity": None,
                "sql": "SELECT 1",
                "action": "execute",
                "intent": None,
                "query_id": None,
            },
            expected_message_fragment="warehouse",
        ),
        UnknownKeywordTestCase(
            description="record routing refuses an unknown keyword",
            function_name="route_diagnostic_log_record",
            arguments={
                "record": log_record("sqlbuild"),
                "internal_only": False,
                "allow_internal": True,
                "include_sql_text": False,
            },
            expected_message_fragment="warehouse",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_unknown_keyword_when_calling_shared_record_function_then_raises_type_error(
    test_case: UnknownKeywordTestCase,
) -> None:
    function: object = getattr(_native, test_case.function_name)

    with pytest.raises(TypeError, match=test_case.expected_message_fragment):
        function(**test_case.arguments, warehouse="orders")  # type: ignore[operator]


@pytest.mark.parametrize(
    "test_case",
    [
        SqlRecordNamesTestCase(
            description="SQL record fields keep sqlbuild names",
            sql="SELECT order_id FROM orders",
            action="execute",
            intent="load orders",
            query_id="query-1",
            expected_message="execute SQL",
            expected_fields={
                "sqlbuild_sql_action": "execute",
                "sqlbuild_sql_digest": (
                    "sha256:48d228ab2c56b176763af04f5695ed73cc8a1f615fe20d426ba4e139dac03f50"
                ),
                "sqlbuild_sql_intent": "load orders",
                "sqlbuild_sql_query_id": "query-1",
            },
        )
    ],
    ids=lambda case: case.description,
)
def test_given_sqlbuild_host_when_building_sql_record_then_fields_keep_sqlbuild_names(
    test_case: SqlRecordNamesTestCase,
) -> None:
    host: DiagnosticHost = diagnostic_host()

    message, fields = host.sql_record(
        context=None,
        identity=None,
        sql=test_case.sql,
        action=test_case.action,
        intent=test_case.intent,
        query_id=test_case.query_id,
    )

    assert (message, fields) == (test_case.expected_message, test_case.expected_fields)


@pytest.mark.parametrize(
    "test_case",
    [
        SharedClassModuleTestCase(
            description=f"{name} reports the SQLBuild module",
            class_name=name,
            expected_module="sqlbuild._native",
        )
        for name in (
            "LocalFilesystemComputeLogStorage",
            "OutputCaptureDispatcher",
            "OutputDeliveryWorker",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_shared_class_when_registered_by_sqlbuild_then_module_is_sqlbuild_native(
    test_case: SharedClassModuleTestCase,
) -> None:
    assert getattr(_native, test_case.class_name).__module__ == test_case.expected_module
