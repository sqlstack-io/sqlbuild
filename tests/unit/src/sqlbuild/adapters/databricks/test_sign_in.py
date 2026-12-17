from unittest.mock import Mock

import pytest

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from sqlbuild.adapters.databricks.classes.databricks_connection import _DatabricksConnection
from tests.unit.src.sqlbuild.adapters.databricks._test_types import (
    DatabricksOAuthTestCase,
    DatabricksSignInTestCase,
)
from tests.unit.src.sqlbuild.adapters.databricks.helpers import RecordingDatabricksAdapter


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksSignInTestCase("old host key", {"host": "example.com"}, "host.*server_hostname"),
        DatabricksSignInTestCase(
            "old warehouse key", {"warehouse_id": "demo"}, "warehouse_id.*http_path"
        ),
        DatabricksSignInTestCase("incomplete pair", {"client_id": "app"}, "client_secret"),
        DatabricksSignInTestCase(
            "mixed methods",
            {"token": "personal", "client_id": "app", "client_secret": "sample"},
            "token.*client_id",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_invalid_sign_in_when_connecting_then_names_the_setting(
    test_case: DatabricksSignInTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    connect: Mock = Mock()
    monkeypatch.setattr("databricks.sql.connect", connect)
    with pytest.raises(AdapterUserError, match=test_case.expected_error):
        DatabricksAdapter().connect(
            {
                "server_hostname": "example.com",
                "http_path": "/sql/1.0/warehouses/demo",
                "catalog": "shop",
                **test_case.config,
            }
        )
    connect.assert_not_called()


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksOAuthTestCase(
            description="SQL and cancellation use the same refreshing service principal",
            config={
                "server_hostname": "https://example.com",
                "http_path": "/sql/1.0/warehouses/demo",
                "catalog": "shop",
                "client_id": "app",
                "client_secret": "sample",
            },
            expected_host="https://example.com",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_oauth_when_connecting_then_sql_and_cancellation_share_the_identity(
    test_case: DatabricksOAuthTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    connect: Mock = Mock()
    sdk: Mock = Mock()
    request: Mock = Mock()
    monkeypatch.setattr("databricks.sql.connect", connect)
    monkeypatch.setattr("databricks.sdk.core.Config", sdk)
    monkeypatch.setattr("requests.request", request)

    connection: _DatabricksConnection = RecordingDatabricksAdapter().connect(test_case.config)
    sdk.assert_called_once_with(
        host=test_case.expected_host, client_id="app", client_secret="sample", auth_type="oauth-m2m"
    )
    assert connect.call_args.kwargs["server_hostname"] == "example.com"
    assert connect.call_args.kwargs["access_token"] is None
    assert connect.call_args.kwargs["credentials_provider"]() is sdk.return_value.authenticate
    connection.cancel_statement("example")
    assert request.call_args.kwargs["headers"] is sdk.return_value.authenticate.return_value
