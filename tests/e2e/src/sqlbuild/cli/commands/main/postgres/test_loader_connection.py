"""A target's `loader_connection` writes every load and loaders' own bookkeeping; models stay on `connection`."""

from __future__ import annotations

import subprocess
import uuid
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresLoaderConnectionE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_loader_roles_project_files,
    build_unique_schema_name,
    create_loader_roles_warehouse,
    drop_loader_roles_warehouse,
    fetch_postgres_rows,
    postgres_table_owners,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_EARLIER_LOAD: str = (
    "CREATE SCHEMA {raw}; "
    "CREATE TABLE {raw}.raw_events (event_id BIGINT, _sqlload_load_id TEXT, "
    "_sqlload_loaded_at TIMESTAMPTZ); "
    "INSERT INTO {raw}.raw_events VALUES (0, 'earlier', now());"
)
_TRANSFORMER_INSERTS: str = "GRANT INSERT ON {raw}.raw_events TO {transformer};"
_NO_NEW_SCHEMAS: str = "REVOKE CREATE ON DATABASE {dbname} FROM {loader};"
_OWNERS: dict[tuple[int, str], int] = {
    (1, r"raw\_%"): 0,
    (1, r"shop\_\_orders"): 0,
    (1, r"\_sqlload%"): 0,
    (1, r"\_sqlbuild%"): 0,
    (0, r"event\_notes"): 1,
    (0, r"\_sqlbuild%"): 1,
}


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresLoaderConnectionE2ETestCase(
            description="the first build creates the raw schema and its tables as the loader",
            loader_connection='loader_connection = "loader"\n',
            expected_owner_roles=_OWNERS,
            expected_rows=((1, 1), (2, 1)),
        ),
        PostgresLoaderConnectionE2ETestCase(
            description="a loader connection with a libpq key SQLLoad can't use yet still loads",
            loader_connection='loader_connection = "loader"\n',
            loader_keys='krbsrvname = "postgres"\n',
            expected_owner_roles=_OWNERS,
            expected_rows=((1, 1), (2, 1)),
        ),
        PostgresLoaderConnectionE2ETestCase(
            description="a load adding a column to the loader's raw table alters it as the loader",
            loader_connection='loader_connection = "loader"\n',
            loader_setup=_EARLIER_LOAD,
            admin_setup=_NO_NEW_SCHEMAS,
            expected_owner_roles=_OWNERS,
            expected_rows=((0, 1), (1, 1), (2, 1)),
        ),
        PostgresLoaderConnectionE2ETestCase(
            description="a reload empties and refills the loader's raw table in place",
            loader_connection='loader_connection = "loader"\n',
            loader_setup=_EARLIER_LOAD,
            admin_setup=_NO_NEW_SCHEMAS,
            build_args=("--reload",),
            expected_owner_roles=_OWNERS,
            expected_rows=((1, 1), (2, 1)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_loader_connection_when_building_then_loads_write_through_it(
    tmp_path: Path,
    test_case: PostgresLoaderConnectionE2ETestCase,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="sqb_loader_roles")
    schemas: tuple[str, str] = (schema, f"{schema}_raw")
    suffix: str = uuid.uuid4().hex[:8]
    roles: tuple[str, str] = (f"sqb_loader_{suffix}", f"sqb_transformer_{suffix}")
    create_loader_roles_warehouse(
        schemas=schemas,
        config=postgres_e2e_config,
        roles=roles,
        setup=(test_case.loader_setup, test_case.admin_setup),
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="loader_roles",
        repo_files=build_loader_roles_project_files(
            schemas=schemas,
            config=postgres_e2e_config,
            roles=roles,
            loader_connection=test_case.loader_connection,
            landing=tmp_path / "loader_roles" / "landing",
            loader_keys=test_case.loader_keys,
        ),
    )

    try:
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build", *test_case.build_args), project_dir=project_dir
        )
        assert result.returncode == 0, result.stdout + result.stderr
        owners: dict[tuple[int, str], set[str]] = {
            (index, pattern): set(
                postgres_table_owners(
                    schemas=(schemas[index],), config=postgres_e2e_config, pattern=pattern
                ).values()
            )
            for index, pattern in test_case.expected_owner_roles
        }
        raw_schema_owner: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            config=postgres_e2e_config,
            sql=(
                f"SELECT pg_get_userbyid(nspowner) FROM pg_namespace WHERE nspname = '{schemas[1]}'"
            ),
        )
        added_columns: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            config=postgres_e2e_config,
            sql=(
                "SELECT column_name FROM information_schema.columns WHERE "
                f"table_schema = '{schemas[1]}' AND table_name = 'raw_events' "
                "AND column_name = 'event_kind'"
            ),
        )
        rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            config=postgres_e2e_config,
            sql=f"SELECT event_id, note_id FROM {schema}.event_notes ORDER BY event_id",
        )

        assert owners == {
            place: {roles[role]} for place, role in test_case.expected_owner_roles.items()
        }
        assert raw_schema_owner == ((roles[0],),)
        assert added_columns == (("event_kind",),)
        assert rows == test_case.expected_rows
    finally:
        drop_loader_roles_warehouse(schemas=schemas, config=postgres_e2e_config, roles=roles)


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresLoaderConnectionE2ETestCase(
            description="the transformer can't add a column to the loader's raw table",
            loader_connection="",
            loader_setup=_EARLIER_LOAD,
            admin_setup=_TRANSFORMER_INSERTS,
            expected_fragments=(
                "must be owner of table raw_events",
                "ADD COLUMN",
                "loader_connection",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_no_loader_connection_when_loading_the_loaders_table_then_it_names_the_fix(
    tmp_path: Path,
    test_case: PostgresLoaderConnectionE2ETestCase,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="sqb_loader_roles")
    schemas: tuple[str, str] = (schema, f"{schema}_raw")
    suffix: str = uuid.uuid4().hex[:8]
    roles: tuple[str, str] = (f"sqb_loader_{suffix}", f"sqb_transformer_{suffix}")
    create_loader_roles_warehouse(
        schemas=schemas,
        config=postgres_e2e_config,
        roles=roles,
        setup=(test_case.loader_setup, test_case.admin_setup),
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="loader_roles",
        repo_files=build_loader_roles_project_files(
            schemas=schemas,
            config=postgres_e2e_config,
            roles=roles,
            loader_connection=test_case.loader_connection,
            landing=tmp_path / "loader_roles" / "landing",
        ),
    )

    try:
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        output: str = result.stdout + result.stderr

        assert result.returncode != 0, output
        assert all(fragment in output for fragment in test_case.expected_fragments), output
        assert f"user: {roles[1]}" in output, output
        assert f"table: {schemas[1]}.raw_events" in output, output
        assert "Its node result row was not recorded" in output, output
    finally:
        drop_loader_roles_warehouse(schemas=schemas, config=postgres_e2e_config, roles=roles)


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresLoaderConnectionE2ETestCase(
            description="a load the transformer can't insert into is refused before it runs",
            loader_connection="",
            loader_setup=_EARLIER_LOAD,
            expected_rows=((0,),),
            expected_fragments=(
                "N011",
                "lacks INSERT on table {raw}.raw_events",
                "loader_connection",
            ),
        ),
        PostgresLoaderConnectionE2ETestCase(
            description="a reload the transformer can't delete from is refused before it runs",
            loader_connection="",
            loader_setup=_EARLIER_LOAD,
            admin_setup=_TRANSFORMER_INSERTS,
            build_args=("--reload",),
            expected_rows=((0,),),
            expected_fragments=(
                "N011",
                "lacks DELETE on table {raw}.raw_events",
                "loader_connection",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_its_identity_cannot_write_when_building_then_only_that_load_is_refused(
    tmp_path: Path,
    test_case: PostgresLoaderConnectionE2ETestCase,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="sqb_loader_roles")
    schemas: tuple[str, str] = (schema, f"{schema}_raw")
    suffix: str = uuid.uuid4().hex[:8]
    roles: tuple[str, str] = (f"sqb_loader_{suffix}", f"sqb_transformer_{suffix}")
    create_loader_roles_warehouse(
        schemas=schemas,
        config=postgres_e2e_config,
        roles=roles,
        setup=(test_case.loader_setup, test_case.admin_setup),
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="loader_roles",
        repo_files=build_loader_roles_project_files(
            schemas=schemas,
            config=postgres_e2e_config,
            roles=roles,
            loader_connection=test_case.loader_connection,
            landing=tmp_path / "loader_roles" / "landing",
        ),
    )

    try:
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build", *test_case.build_args), project_dir=project_dir
        )
        output: str = result.stdout + result.stderr
        standalone: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            config=postgres_e2e_config, sql=f"SELECT id FROM {schemas[0]}.standalone"
        )
        raw_rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            config=postgres_e2e_config, sql=f"SELECT event_id FROM {schemas[1]}.raw_events"
        )

        assert result.returncode != 0, output
        assert all(
            fragment.format(raw=schemas[1]) in output for fragment in test_case.expected_fragments
        ), output
        assert f"user: {roles[1]}" in output, output
        assert standalone == ((1,),)
        assert raw_rows == test_case.expected_rows
    finally:
        drop_loader_roles_warehouse(schemas=schemas, config=postgres_e2e_config, roles=roles)


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
