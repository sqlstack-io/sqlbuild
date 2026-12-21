"""E2E coverage for a `load:` into Postgres keeping the table its readers' views and grants use."""

from __future__ import annotations

import subprocess
import uuid
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresLoadTableE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_unique_schema_name,
    execute_postgres_sql,
    fetch_postgres_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_BUILDERS_TABLE: str = (
    "CREATE TABLE {raw}.shop__orders (id BIGINT NOT NULL UNIQUE); "
    "ALTER TABLE {raw}.shop__orders OWNER TO {builder}; "
    "INSERT INTO {raw}.shop__orders VALUES (0);"
)
_ADMINS_TABLE: str = (
    "CREATE TABLE {raw}.shop__orders (id BIGINT NOT NULL UNIQUE); "
    "GRANT SELECT, INSERT ON {raw}.shop__orders TO {builder}; "
    "INSERT INTO {raw}.shop__orders VALUES (0);"
)
_READERS: str = (
    "CREATE VIEW {raw}.orders_view AS SELECT id FROM {raw}.shop__orders; "
    "GRANT USAGE ON SCHEMA {raw} TO {reader}; "
    "GRANT SELECT ON {raw}.shop__orders, {raw}.orders_view TO {reader};"
)


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresLoadTableE2ETestCase(
            description="a reload refills the table in place, keeping its view and grant",
            setup="",
            first_rows="id\n1\n2\n",
            second_rows="id\n3\n",
            write_strategy="append",
            build_args=("--reload",),
            expected_exit_code=0,
            expected_fragment="load shop OK",
            expected_rows=((3, None),),
        ),
        PostgresLoadTableE2ETestCase(
            description="a new source column is added to a table SQLLoad didn't create",
            setup=_BUILDERS_TABLE,
            first_rows="id\n1\n",
            second_rows="id,kind\n2,x\n",
            write_strategy="merge\n  unique_key: [id]",
            build_args=(),
            expected_exit_code=0,
            expected_fragment="load shop OK",
            expected_rows=((0, None), (1, None), (2, "x")),
        ),
        PostgresLoadTableE2ETestCase(
            description="a new column for a table the builder doesn't own is refused by name",
            setup=_ADMINS_TABLE,
            first_rows="id\n1\n",
            second_rows="id,kind\n2,x\n",
            write_strategy="merge\n  unique_key: [id]",
            build_args=(),
            expected_exit_code=1,
            expected_fragment=(
                "the table lacks kind, which this load adds, and SQLLoad didn't create it: adding a "
                "column needs the owner of the table and of each of its partitions, and the "
                "load's role is not a member of role {owner}"
            ),
            expected_rows=((0, None), (1, None)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_table_readers_use_when_building_again_then_it_keeps_their_view_and_grant(
    tmp_path: Path, test_case: PostgresLoadTableE2ETestCase, postgres_e2e_config: dict[str, object]
) -> None:
    schema: str = build_unique_schema_name(prefix="sqb_load_tables")
    raw: str = f"{schema}_raw"
    suffix: str = uuid.uuid4().hex[:8]
    builder: str = f"sqb_builder_{suffix}"
    reader: str = f"sqb_reader_{suffix}"
    names: dict[str, str] = {"raw": raw, "builder": builder, "reader": reader}
    execute_postgres_sql(
        config=postgres_e2e_config,
        sql=(
            f"CREATE ROLE {builder} LOGIN PASSWORD 'secret'; CREATE ROLE {reader}; "
            f"GRANT CREATE ON DATABASE {postgres_e2e_config['dbname']} TO {builder}; "
            f"CREATE SCHEMA {schema} AUTHORIZATION {builder}; "
            f"CREATE SCHEMA {raw} AUTHORIZATION {builder}; " + test_case.setup.format(**names)
        ),
    )
    landing: Path = tmp_path / "load_tables" / "landing"
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="load_tables",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "load_tables"\nadapter = "postgres"\ndefault_target = "dev"\n'
                'extra_paths = ["landing"]\n\n'
                f'[connections.builder]\nhost = "{postgres_e2e_config["host"]}"\n'
                f"port = {postgres_e2e_config['port']}\n"
                f'dbname = "{postgres_e2e_config["dbname"]}"\n'
                f'user = "{builder}"\npassword = "secret"\n\n'
                f'[connections.landing]\nkind = "filesystem"\nroot = "{landing.as_posix()}"\n\n'
                f'[targets.dev]\nconnection = "builder"\nschema = "{schema}"\n'
                f'loader_schema = "{raw}"\n'
            ),
            "sql/sources/shop.yml": (
                "load:\n  name: shop\n  kind: files\n  connection: landing\n"
                "  path: orders/\n  format: csv\n  table_name: shop__orders\n"
                f"  write_strategy: {test_case.write_strategy}\n"
                "sources:\n  - name: shop__orders\n    description: Orders.\n"
                "    columns:\n      - name: id\n        type: BIGINT\n"
            ),
            "landing/orders/orders.csv": test_case.first_rows,
        },
    )

    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        execute_postgres_sql(config=postgres_e2e_config, sql=_READERS.format(**names))
        (landing / "orders" / "orders.csv").write_text(test_case.second_rows, encoding="utf-8")
        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build", *test_case.build_args), project_dir=project_dir
        )
        output: str = " ".join((second.stdout + second.stderr).split())
        rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            config=postgres_e2e_config,
            sql=f"SELECT id, to_jsonb(t) ->> 'kind' FROM {raw}.shop__orders AS t ORDER BY id",
        )
        readers: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            config=postgres_e2e_config,
            sql=(
                f"SELECT (SELECT count(*) FROM {raw}.orders_view), "
                f"has_table_privilege('{reader}', '{raw}.shop__orders', 'SELECT')"
            ),
        )

        assert second.returncode == test_case.expected_exit_code, output
        assert test_case.expected_fragment.format(owner=postgres_e2e_config["user"]) in output, (
            output
        )
        assert rows == test_case.expected_rows, output
        assert readers == ((len(test_case.expected_rows), True),), output
    finally:
        execute_postgres_sql(
            config=postgres_e2e_config,
            sql=(
                f"DROP SCHEMA {raw} CASCADE; DROP SCHEMA {schema} CASCADE; "
                f"DROP OWNED BY {builder}, {reader}; DROP ROLE {builder}; DROP ROLE {reader};"
            ),
        )
