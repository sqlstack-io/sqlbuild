from __future__ import annotations

from types import SimpleNamespace

import pytest

from sqlbuild.observability import invocation_scope
from sqlbuild.runtime.query_tags.main.invocation_tags_scope import invocation_tags_scope
from sqlbuild.runtime.query_tags.main.statement_tags import statement_tags
from tests.unit.src.sqlbuild.runtime.query_tags._test_types import InvocationTagsTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        InvocationTagsTestCase(
            description="the command and target come from the parsed arguments",
            args=SimpleNamespace(command="test", target="dev"),
            target=None,
            external_context={},
            expected_tags={"app": "sqlbuild", "command": "test", "target": "dev", "run_id": "i-1"},
        ),
        InvocationTagsTestCase(
            description="the resolved target wins and the worker's job is named",
            args=SimpleNamespace(command="build", target="dev"),
            target="prod",
            external_context={"integration": {"job_name": "nightly"}},
            expected_tags={
                "app": "sqlbuild",
                "command": "build",
                "target": "prod",
                "job": "nightly",
                "run_id": "i-1",
            },
        ),
        InvocationTagsTestCase(
            description="a command without a target or a malformed job context names neither",
            args=SimpleNamespace(command="init"),
            target=None,
            external_context={"integration": "nightly"},
            expected_tags={"app": "sqlbuild", "command": "init", "run_id": "i-1"},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_invocation_when_reading_statement_tags_then_they_name_its_command_and_target(
    test_case: InvocationTagsTestCase,
) -> None:
    with (
        invocation_scope("i-1"),
        invocation_tags_scope(
            args=test_case.args,
            target=test_case.target,
            external_context=test_case.external_context,
        ),
    ):
        tags: dict[str, str | int] = statement_tags()

    assert tags == test_case.expected_tags
    assert statement_tags() == {"app": "sqlbuild"}
