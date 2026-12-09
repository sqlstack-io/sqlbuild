from __future__ import annotations

from types import SimpleNamespace

import pytest

from sqlbuild.observability import invocation_scope
from sqlbuild.runtime.observability.query_tags.main.invocation_tags_scope import (
    invocation_tags_scope,
)
from sqlbuild.runtime.observability.query_tags.main.statement_tags import statement_tags
from sqlbuild.runtime.observability.query_tags.main.user_query_tag_scope import user_query_tag_scope
from tests.unit.src.sqlbuild.runtime.observability.query_tags._test_types import (
    InvocationTagsTestCase,
    NestedInvocationTagsTestCase,
    UserQueryTagScopeTestCase,
)


@pytest.mark.parametrize(
    "test_case",
    [
        InvocationTagsTestCase(
            description="the command and target come from the parsed arguments",
            args=SimpleNamespace(command="test", target="dev"),
            target=None,
            external_context={},
            expected_tags={
                "app": "sqlbuild",
                "command": "test",
                "target": "dev",
                "invocation_id": "i-1",
            },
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
                "invocation_id": "i-1",
            },
        ),
        InvocationTagsTestCase(
            description="clone names the target it copies into, not the one it reads",
            args=SimpleNamespace(command="clone", target="dev", to_target="uat"),
            target="dev",
            external_context={},
            expected_tags={
                "app": "sqlbuild",
                "command": "clone",
                "target": "uat",
                "invocation_id": "i-1",
            },
        ),
        InvocationTagsTestCase(
            description="a command without a target or a malformed job context names neither",
            args=SimpleNamespace(command="init"),
            target=None,
            external_context={"integration": "nightly"},
            expected_tags={"app": "sqlbuild", "command": "init", "invocation_id": "i-1"},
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


@pytest.mark.parametrize(
    "test_case",
    [
        NestedInvocationTagsTestCase(
            description="a worker's frozen command and target replace location's, the job stays",
            outer_external_context={"integration": {"job_name": "nightly"}},
            inner_command="build",
            inner_target="prod",
            expected_tags={
                "app": "sqlbuild",
                "command": "build",
                "target": "prod",
                "job": "nightly",
                "invocation_id": "i-1",
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_worker_scope_when_it_names_the_frozen_command_then_the_outer_job_is_kept(
    test_case: NestedInvocationTagsTestCase,
) -> None:
    with (
        invocation_scope("i-1"),
        invocation_tags_scope(
            args=SimpleNamespace(command="location", target=None),
            target=None,
            external_context=test_case.outer_external_context,
        ),
        invocation_tags_scope(command=test_case.inner_command, target=test_case.inner_target),
    ):
        tags: dict[str, str | int] = statement_tags()

    assert tags == test_case.expected_tags


@pytest.mark.parametrize(
    "test_case",
    [
        UserQueryTagScopeTestCase(
            description="a node's own text is added under user",
            text="finance-nightly",
            expected_tags={"app": "sqlbuild", "user": "finance-nightly"},
        ),
        UserQueryTagScopeTestCase(
            description="a node without text adds nothing",
            text=None,
            expected_tags={"app": "sqlbuild"},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_user_query_tag_scope_when_reading_statement_tags_then_only_its_node_has_the_text(
    test_case: UserQueryTagScopeTestCase,
) -> None:
    with user_query_tag_scope(text="outer"), user_query_tag_scope(text=test_case.text):
        tags: dict[str, str | int] = statement_tags()

    assert tags == test_case.expected_tags
    assert statement_tags() == {"app": "sqlbuild"}
