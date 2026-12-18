"""PostgreSQL e2e: a connection's role owns what it builds, and its lost runs still cancel."""

from __future__ import annotations

import pytest

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresRoleCancelE2ETestCase,
    PostgresRoleCaseE2ETestCase,
    PostgresRoleOwnerE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    cancel_role_run,
    execute_postgres_sql,
    fetch_postgres_rows,
)


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresRoleOwnerE2ETestCase(
            description="a role owns the table a build creates",
            connection_keys={"role": "Transformer"},
            expected_owner="Transformer",
        ),
        PostgresRoleOwnerE2ETestCase(
            description="without a role the login owns it",
            connection_keys={},
            expected_owner="role_login",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_role_when_building_then_the_role_owns_the_table(
    test_case: PostgresRoleOwnerE2ETestCase,
    role_login: tuple[str, dict[str, object]],
    postgres_e2e_config: dict[str, object],
) -> None:
    schema, login = role_login
    execute_postgres_sql(
        sql=f"GRANT CREATE ON SCHEMA {schema} TO role_login", config=postgres_e2e_config
    )
    config: dict[str, object] = {**login, **test_case.connection_keys}

    execute_postgres_sql(sql=f"CREATE TABLE {schema}.built (id int)", config=config)

    assert fetch_postgres_rows(
        sql=f"SELECT tableowner FROM pg_tables WHERE schemaname = '{schema}'", config=config
    ) == ((test_case.expected_owner,),)


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresRoleCaseE2ETestCase(
            description="a role named in another case than the lower-case role names that role",
            role="Analyst",
            expected_error=(
                "A404",
                'role "Analyst" does not exist; Postgres role names are case-sensitive here, '
                'did you mean "analyst"?',
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_role_named_in_another_case_when_connecting_then_the_error_names_the_role(
    test_case: PostgresRoleCaseE2ETestCase,
    role_login: tuple[str, dict[str, object]],
    postgres_e2e_config: dict[str, object],
) -> None:
    _, login = role_login
    execute_postgres_sql(
        sql="DO $$ BEGIN CREATE ROLE analyst NOLOGIN; "
        "EXCEPTION WHEN duplicate_object THEN NULL; END $$",
        config=postgres_e2e_config,
    )

    with pytest.raises(AdapterUserError) as raised:
        PostgresAdapter().connect({**login, "role": test_case.role})

    assert (raised.value.code, raised.value.message) == test_case.expected_error


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresRoleCancelE2ETestCase(
            description="a role the connection sets",
            connection_keys={"role": "Transformer"},
            login_setup_sql="SELECT 1",
            expected_outcome=(True, 1, ("cancelled",)),
        ),
        PostgresRoleCancelE2ETestCase(
            description="a role the login takes by default",
            connection_keys={},
            login_setup_sql='ALTER ROLE role_login SET role = "Transformer"',
            expected_outcome=(True, 1, ("cancelled",)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_role_when_cancelling_a_lost_runs_statements_then_they_stop(
    test_case: PostgresRoleCancelE2ETestCase,
    role_login: tuple[str, dict[str, object]],
    postgres_e2e_config: dict[str, object],
) -> None:
    _, login = role_login
    execute_postgres_sql(sql=test_case.login_setup_sql, config=postgres_e2e_config)

    outcome: tuple[bool, int, tuple[str, ...]] = cancel_role_run(
        login=login,
        config={**login, **test_case.connection_keys},
        role="Transformer",
        run_id="role-run",
    )

    assert outcome == test_case.expected_outcome
