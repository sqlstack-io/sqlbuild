"""A target's `loader_connection` writes every load; models stay on `connection`."""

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
    execute_postgres_sql,
    fetch_postgres_rows,
    postgres_table_owners,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresLoaderConnectionE2ETestCase(
            description="loads write as the loader role and models build as the transformer",
            loaded_tables=("raw_events", "raw_notes"),
            built_tables=("event_notes",),
            expected_rows=((1, 1), (2, 1)),
            unset_fragments=("loader_connection", "raw_events"),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_loader_connection_when_building_then_loads_write_through_it(
    tmp_path: Path,
    test_case: PostgresLoaderConnectionE2ETestCase,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="sqb_loader_roles")
    suffix: str = uuid.uuid4().hex[:8]
    loader, transformer = f"sqb_loader_{suffix}", f"sqb_transformer_{suffix}"
    execute_postgres_sql(
        config=postgres_e2e_config,
        sql=(
            f"CREATE ROLE {loader} LOGIN PASSWORD 'secret'; "
            f"CREATE ROLE {transformer} LOGIN PASSWORD 'secret'; "
            f"GRANT CREATE ON DATABASE {postgres_e2e_config['dbname']} TO {loader}, {transformer}; "
            f"CREATE SCHEMA {schema}; "
            f"GRANT USAGE, CREATE ON SCHEMA {schema} TO {loader}, {transformer}; "
            f"ALTER DEFAULT PRIVILEGES FOR ROLE {loader} IN SCHEMA {schema} "
            f"GRANT SELECT ON TABLES TO {transformer}"
        ),
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="loader_roles",
        repo_files=build_loader_roles_project_files(
            schema=schema, config=postgres_e2e_config, roles=(loader, transformer)
        ),
    )
    project_file: Path = project_dir / "sqlbuild_project.toml"

    try:
        set_run: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert set_run.returncode == 0, set_run.stdout + set_run.stderr
        owners: dict[str, str] = postgres_table_owners(schema=schema, config=postgres_e2e_config)
        sqlbuild_owners: set[str] = set(
            postgres_table_owners(
                schema=schema, config=postgres_e2e_config, pattern=r"\_sqlbuild%"
            ).values()
        )
        rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            config=postgres_e2e_config,
            sql=f"SELECT event_id, note_id FROM {schema}.event_notes ORDER BY event_id",
        )
        project_file.write_text(
            project_file.read_text(encoding="utf-8").replace('loader_connection = "loader"\n', ""),
            encoding="utf-8",
        )
        unset_run: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert rows == test_case.expected_rows
        assert {name: owners[name] for name in test_case.loaded_tables} == dict.fromkeys(
            test_case.loaded_tables, loader
        ), owners
        assert {name: owners[name] for name in test_case.built_tables} == dict.fromkeys(
            test_case.built_tables, transformer
        ), owners
        assert sqlbuild_owners == {transformer}, owners
        unset_output: str = unset_run.stdout + unset_run.stderr
        assert unset_run.returncode != 0, unset_output
        assert all(fragment in unset_output for fragment in test_case.unset_fragments), unset_output
        assert transformer in unset_output, unset_output
    finally:
        execute_postgres_sql(
            config=postgres_e2e_config,
            sql=(
                f"DROP SCHEMA IF EXISTS {schema} CASCADE; "
                f"DROP OWNED BY {loader}, {transformer}; "
                f"DROP ROLE IF EXISTS {loader}; DROP ROLE IF EXISTS {transformer}"
            ),
        )


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
