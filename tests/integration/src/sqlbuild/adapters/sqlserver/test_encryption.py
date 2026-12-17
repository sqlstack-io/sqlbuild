"""Exercise the local SQL Server fixture's self-signed certificate."""

import pytest

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from sqlbuild.adapters.sqlserver.classes.sqlserver_connection import _SqlServerConnection
from tests.integration.src.sqlbuild.adapters.sqlserver._test_types import (
    SqlServerEncryptionTestCase,
)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerEncryptionTestCase("secure defaults", {}, "trust_server_certificate = true"),
        SqlServerEncryptionTestCase(
            "explicit encryption", {"encrypt": True}, "trust_server_certificate = true"
        ),
        SqlServerEncryptionTestCase(
            "encryption on", {"encrypt": "on"}, "trust_server_certificate = true"
        ),
        SqlServerEncryptionTestCase(
            "required encryption",
            {"encrypt": "required", "trust_server_certificate": False},
            "trust_server_certificate = true",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_self_signed_server_when_connecting_then_only_explicit_trust_allows_encrypted_login(
    test_case: SqlServerEncryptionTestCase,
    adapter: SqlServerAdapter,
    sqlserver_container_config: dict[str, object],
) -> None:
    config: dict[str, object] = dict(sqlserver_container_config)
    config.pop("trust_server_certificate", None)
    config.update(test_case.config)
    with pytest.raises(AdapterUserError, match=test_case.expected_error):
        adapter.connect(config)

    connection: _SqlServerConnection = adapter.connect({**config, "trust_server_certificate": True})
    try:
        assert (
            connection.execute(
                "SELECT encrypt_option FROM sys.dm_exec_connections WHERE session_id = @@SPID"
            ).fetchone()[0]
            == "TRUE"
        )
    finally:
        connection.close()
