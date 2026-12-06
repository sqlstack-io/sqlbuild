"""Public seed CSV reading entrypoint."""

from __future__ import annotations

from pathlib import Path

from sqlbuild._native import SeedCsvSettings
from sqlbuild.adapter.contract._helpers.seed_csv import read_seed_csv_rows as _read


def read_seed_csv_rows(
    *, file_path: Path, column_names: tuple[str, ...], csv_settings: SeedCsvSettings
) -> list[tuple[str | None, ...]]:
    """Each CSV row's values for `column_names`, read by header name, configured nulls as None."""

    return _read(file_path=file_path, column_names=column_names, csv_settings=csv_settings)
