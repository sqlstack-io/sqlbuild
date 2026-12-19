from __future__ import annotations

from contextlib import nullcontext
from types import SimpleNamespace

import pytest

from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapter.contract.models import RelationGrant
from sqlbuild.adapters.bigquery._helpers.grants import bigquery_policy_grants
from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter
from sqlbuild.adapters.bigquery.classes.bigquery_connection import _BigQueryConnection
from tests.unit.src.sqlbuild.adapters.bigquery._test_types import (
    BigQueryKeptGrantsRenderTestCase,
    BigQueryLayoutKeptGrantsTestCase,
    BigQueryPolicyGrantsTestCase,
)
from tests.unit.src.sqlbuild.adapters.bigquery.helpers import FakeBigQueryJobClient

_VIEWER: str = "roles/bigquery.dataViewer"
_EDITOR: str = "roles/bigquery.dataEditor"
_CONDITIONAL: dict[str, object] = {
    "role": _VIEWER,
    "members": {"user:b@example.com"},
    "condition": {"expression": "request.time < timestamp('2027-01-01')"},
}
_SET_POLICY: str = "bigquery.tables.setIamPolicy"
_WORKLOAD: str = "principalSet://iam.googleapis.com/locations/global/pools/p/*"


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryPolicyGrantsTestCase(
            description="each member of each role, with public members in GRANT's spelling",
            bindings=(
                {"role": _VIEWER, "members": {"user:b@example.com", "allUsers"}},
                {"role": _EDITOR, "members": {"group:loaders@example.com"}},
            ),
            expected_grants=(
                (_VIEWER, "specialGroup:allUsers"),
                (_VIEWER, "user:b@example.com"),
                (_EDITOR, "group:loaders@example.com"),
            ),
        ),
        BigQueryPolicyGrantsTestCase(
            description="a deleted member is left out",
            bindings=(
                {
                    "role": _VIEWER,
                    "members": {"deleted:user:gone@example.com?uid=1", "domain:example.com"},
                },
            ),
            expected_grants=((_VIEWER, "domain:example.com"),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_table_iam_bindings_when_reading_kept_grants_then_each_member_is_a_grant(
    test_case: BigQueryPolicyGrantsTestCase,
) -> None:
    assert bigquery_policy_grants(test_case.bindings) == tuple(
        RelationGrant(privilege=role, grantee=member) for role, member in test_case.expected_grants
    )


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryKeptGrantsRenderTestCase(
            description="a new stage gets every kept binding",
            live_bindings=(
                {"role": _VIEWER, "members": {"user:b@example.com"}},
                {"role": _EDITOR, "members": {"allUsers"}},
            ),
            held_bindings=(),
            expected_rendered=[
                (
                    f'GRANT `{_VIEWER}` ON TABLE `shop.sales.orders` TO "user:b@example.com"',
                    f'GRANT `{_EDITOR}` ON TABLE `shop.sales.orders` TO "specialGroup:allUsers"',
                )
            ],
            expected_outcome=nullcontext(),
        ),
        BigQueryKeptGrantsRenderTestCase(
            description="a table that kept its policy is granted nothing",
            live_bindings=(
                {"role": _VIEWER, "members": {"user:b@example.com"}},
                {"role": _EDITOR, "members": {"allUsers"}},
                _CONDITIONAL,
            ),
            held_bindings=(
                {"role": _VIEWER, "members": {"user:b@example.com", "user:c@example.com"}},
                {"role": _EDITOR, "members": {"allUsers"}},
                _CONDITIONAL,
            ),
            expected_rendered=[()],
            expected_outcome=nullcontext(),
        ),
        BigQueryKeptGrantsRenderTestCase(
            description="the same member under another role is still granted",
            live_bindings=({"role": _EDITOR, "members": {"user:b@example.com"}},),
            held_bindings=({"role": _VIEWER, "members": {"user:b@example.com"}},),
            expected_rendered=[
                (f'GRANT `{_EDITOR}` ON TABLE `shop.sales.orders` TO "user:b@example.com"',)
            ],
            expected_outcome=nullcontext(),
        ),
        BigQueryKeptGrantsRenderTestCase(
            description="a missing conditional binding is refused, not granted without it",
            live_bindings=(_CONDITIONAL,),
            held_bindings=({"role": _VIEWER, "members": {"user:b@example.com"}},),
            expected_rendered=[],
            expected_outcome=pytest.raises(AdapterUserError, match="user:b@example.com"),
        ),
        BigQueryKeptGrantsRenderTestCase(
            description="a conditional binding read as a version 1 policy is refused",
            live_bindings=(
                {"role": f"{_VIEWER}_withcond_1a2b", "members": {"user:b@example.com"}},
            ),
            held_bindings=(),
            expected_rendered=[],
            expected_outcome=pytest.raises(AdapterUserError, match="user:b@example.com"),
        ),
        BigQueryKeptGrantsRenderTestCase(
            description="a missing member GRANT cannot name is refused, not dropped",
            live_bindings=({"role": _VIEWER, "members": {_WORKLOAD}},),
            held_bindings=(),
            expected_rendered=[],
            expected_outcome=pytest.raises(AdapterUserError, match=_WORKLOAD.replace("*", r"\*")),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_kept_grants_when_rendering_for_a_table_then_only_missing_bindings_are_granted(
    test_case: BigQueryKeptGrantsRenderTestCase,
) -> None:
    requested: list[str] = []

    def get_iam_policy(table_id: str) -> SimpleNamespace:
        requested.append(table_id)
        return SimpleNamespace(bindings=list(test_case.held_bindings))

    connection: SimpleNamespace = SimpleNamespace(
        client=SimpleNamespace(get_iam_policy=get_iam_policy)
    )
    adapter: BigQueryAdapter = BigQueryAdapter()
    grants: tuple[RelationGrant, ...] = bigquery_policy_grants(test_case.live_bindings)

    rendered: list[tuple[str, ...]] = []
    with test_case.expected_outcome:
        rendered.append(
            adapter.render_kept_table_grants(
                connection=connection, grants=grants, destination="`shop`.`sales`.`orders`"
            )
        )

    assert (rendered, requested) == (test_case.expected_rendered, ["shop.sales.orders"])


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryLayoutKeptGrantsTestCase(
            description="the recreated table gets its bindings back",
            bindings=({"role": _VIEWER, "members": {"user:b@example.com"}},),
            permissions=(_SET_POLICY,),
            expected_deleted=["p.raw.orders"],
            expected_grants=[f'GRANT `{_VIEWER}` ON TABLE `p.raw.orders` TO "user:b@example.com"'],
            expected_outcome=nullcontext(),
        ),
        BigQueryLayoutKeptGrantsTestCase(
            description="a table without bindings is recreated without the IAM check",
            bindings=(),
            permissions=(),
            expected_deleted=["p.raw.orders"],
            expected_grants=[],
            expected_outcome=nullcontext(),
        ),
        BigQueryLayoutKeptGrantsTestCase(
            description="without the right to set IAM, the live table is kept",
            bindings=({"role": _VIEWER, "members": {"user:b@example.com"}},),
            permissions=(),
            expected_deleted=[],
            expected_grants=[],
            expected_outcome=pytest.raises(AdapterUserError, match=_SET_POLICY),
        ),
        BigQueryLayoutKeptGrantsTestCase(
            description="a conditional binding keeps the live table",
            bindings=(_CONDITIONAL,),
            permissions=(_SET_POLICY,),
            expected_deleted=[],
            expected_grants=[],
            expected_outcome=pytest.raises(AdapterUserError, match="user:b@example.com"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_changed_layout_when_replacing_a_bound_table_then_its_bindings_are_kept(
    test_case: BigQueryLayoutKeptGrantsTestCase,
) -> None:
    client: FakeBigQueryJobClient = FakeBigQueryJobClient(
        layouts_differ=True, bindings=test_case.bindings, permissions=test_case.permissions
    )

    def replace() -> None:
        BigQueryAdapter().replace_table_from_relation(
            connection=_BigQueryConnection(client=client, location=None),
            destination="`p.raw.orders`",
            origin="`p.raw.orders__stage`",
            statement_recorder=StatementRecorder(),
        )

    with test_case.expected_outcome:
        replace()

    assert (client.deleted, [sql for sql, _ in client.queries]) == (
        test_case.expected_deleted,
        test_case.expected_grants,
    )
