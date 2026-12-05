"""Shared seed CSV reading and null handling."""

from __future__ import annotations

import csv
from pathlib import Path

from sqlbuild._native import SeedCsvSettings

_DEFAULT_NULL_VALUE: str = ""


def get_seed_csv_null_values(csv_settings: SeedCsvSettings) -> tuple[str, ...]:
    """Return global CSV values that represent SQL nulls."""

    null_values: list[str] = []
    if csv_settings.keep_default_na is not False:
        null_values.append(_DEFAULT_NULL_VALUE)
    if isinstance(csv_settings.na_values, tuple):
        null_values.extend(str(value) for value in csv_settings.na_values)
    return tuple(dict.fromkeys(null_values))


def normalize_seed_csv_value(
    *, value: str | None, column_name: str, csv_settings: SeedCsvSettings
) -> str | None:
    """Convert configured CSV null representations to None."""

    if value is None:
        return None
    if value in get_seed_csv_null_values(csv_settings):
        return None
    if isinstance(csv_settings.na_values, dict):
        column_null_values: tuple[object, ...] = csv_settings.na_values.get(column_name, ())
        if value in {str(item) for item in column_null_values}:
            return None
    return value


def read_seed_csv_rows(
    *, file_path: Path, column_names: tuple[str, ...], csv_settings: SeedCsvSettings
) -> list[tuple[str | None, ...]]:
    """Each CSV row's values for `column_names`, read by header name, configured nulls as None."""

    rows: list[tuple[str | None, ...]] = []
    with file_path.open("r", encoding=csv_settings.encoding or "utf-8", newline="") as seed_file:
        reader: csv.DictReader[str] = csv.DictReader(
            seed_file,
            delimiter=csv_settings.delimiter or ",",
            quotechar=csv_settings.quotechar or '"',
            escapechar=csv_settings.escapechar,
            doublequote=True if csv_settings.doublequote is None else csv_settings.doublequote,
            skipinitialspace=False
            if csv_settings.skipinitialspace is None
            else csv_settings.skipinitialspace,
        )
        row: dict[str, str] | None
        for row in reader:
            if row is None:
                continue
            rows.append(
                tuple(
                    normalize_seed_csv_value(
                        value=row.get(column_name),
                        column_name=column_name,
                        csv_settings=csv_settings,
                    )
                    for column_name in column_names
                )
            )
    return rows
