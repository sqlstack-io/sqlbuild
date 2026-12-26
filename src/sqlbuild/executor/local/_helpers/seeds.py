"""Seeds a local run loads from their project files, typed as the warehouse types them on load."""

from __future__ import annotations

from collections.abc import Callable, Iterator, Sequence
from typing import Any

from sqlbuild.adapter.contract.main.read_seed_csv_rows import read_seed_csv_rows
from sqlbuild.executor.local._helpers.conversion import converted
from sqlbuild.executor.local._helpers.schema import resolved_name
from sqlbuild.executor.local.constants import (
    CONVERTED_DIALECT,
    SEED_FILE_REASON_CATEGORY,
    SEED_TYPE_REASON_CATEGORY,
    SQLBABEL_PANIC_CATEGORY,
)
from sqlbuild.executor.local.models import ConvertedSql, LocalRefusal, LocalSeed, LocalSeedCast

_TEXT_TYPE: str = "VARCHAR"
_INSERT_BATCH_ROWS: int = 1000


def local_seed_cast(
    *, seed: LocalSeed, text_table: str, dialect: str | None, time_zone: str | None, help: str
) -> LocalSeedCast | tuple[LocalRefusal, ...]:
    """SQL typing `text_table` as the seed's declared columns, cast as the warehouse loads it."""

    if not seed.file_path.is_file():
        return (
            LocalRefusal(
                category=SEED_FILE_REASON_CATEGORY,
                construct=f"seed:{seed.name}",
                reason=f"seed '{seed.name}' has no file at {seed.path}",
                help=help,
            ),
        )
    sql: str = _cast_sql(text_table=text_table, columns=seed.columns)
    if dialect != CONVERTED_DIALECT:
        return LocalSeedCast(sql=sql)
    conversion: ConvertedSql = _converted_cast(
        seed=seed, text_table=text_table, sql=sql, time_zone=time_zone
    )
    if conversion.converted:
        return LocalSeedCast(sql=conversion.sql, macros=conversion.macros)
    panics: tuple[LocalRefusal, ...] = tuple(
        LocalRefusal(
            category=refusal["category"], construct=refusal["construct"], reason=refusal["reason"]
        )
        for refusal in conversion.refusals
        if refusal["category"] == SQLBABEL_PANIC_CATEGORY
    )
    if panics:
        return panics
    refused: list[tuple[str, str]] = [
        column
        for column in seed.columns
        if not _converted_cast(
            seed=seed,
            text_table=text_table,
            sql=_cast_sql(text_table=text_table, columns=(column,)),
            time_zone=time_zone,
        ).converted
    ] or list(seed.columns)
    return tuple(
        LocalRefusal(
            category=SEED_TYPE_REASON_CATEGORY,
            construct=f"{column_type} ({seed.name}.{resolved_name(name)})",
            reason=(
                f"seed '{seed.name}' column {resolved_name(name)} has type {column_type}, "
                "which SQLBabel can't load into DuckDB"
            ),
            help=help,
        )
        for name, column_type in refused
    )


def seed_columns(seed: LocalSeed) -> list[list[str]]:
    """The seed's columns and declared types, as SQLBabel's schema names them."""

    return [[resolved_name(name), column_type] for name, column_type in seed.columns]


def load_local_seed(
    *,
    seed: LocalSeed,
    cast: LocalSeedCast,
    text_table: str,
    destination: str,
    execute: Callable[..., Any],
) -> None:
    """Read the seed's CSV as `sqb seed` does into `text_table`, then type it into `destination`."""

    rows: list[tuple[str | None, ...]] = read_seed_csv_rows(
        file_path=seed.file_path,
        column_names=tuple(name for name, _ in seed.columns),
        csv_settings=seed.csv_settings,
    )
    text: str = _quoted(text_table)
    _ = execute(
        sql=f"CREATE OR REPLACE TABLE {text} ("
        + ", ".join(f"{_quoted(resolved_name(name))} {_TEXT_TYPE}" for name, _ in seed.columns)
        + ")"
    )
    for batch in _batches(rows):
        _ = execute(sql=f"INSERT INTO {text} VALUES " + ", ".join(_values(row) for row in batch))
    for macro in cast.macros:
        _ = execute(sql=macro)
    _ = execute(sql=f"CREATE OR REPLACE TABLE {destination} AS {cast.sql}")
    _ = execute(sql=f"DROP TABLE {text}")


def _cast_sql(*, text_table: str, columns: Sequence[tuple[str, str]]) -> str:
    projection: str = ", ".join(
        f"CAST({_quoted(resolved_name(name))} AS {column_type}) AS {_quoted(resolved_name(name))}"
        for name, column_type in columns
    )
    return f"SELECT {projection} FROM {_quoted(text_table.upper())}"


def _converted_cast(
    *, seed: LocalSeed, text_table: str, sql: str, time_zone: str | None
) -> ConvertedSql:
    return converted(
        sql=sql,
        schema={
            "relations": {
                text_table.upper(): [[resolved_name(name), _TEXT_TYPE] for name, _ in seed.columns]
            }
        },
        time_zone=time_zone,
        path=f"seed {seed.name}",
    )


def _quoted(identifier: str) -> str:
    return '"' + identifier.replace('"', '""') + '"'


def _values(row: tuple[str | None, ...]) -> str:
    return (
        "("
        + ", ".join(
            "NULL" if value is None else "'" + value.replace("'", "''") + "'" for value in row
        )
        + ")"
    )


def _batches(rows: list[tuple[str | None, ...]]) -> Iterator[list[tuple[str | None, ...]]]:
    for start in range(0, len(rows), _INSERT_BATCH_ROWS):
        yield rows[start : start + _INSERT_BATCH_ROWS]
