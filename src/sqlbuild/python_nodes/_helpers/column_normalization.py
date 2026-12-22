"""Column declaration normalization for dataset-like Python nodes."""

from collections.abc import Sequence
from typing import cast

from dagnet.python_nodes.main.normalize_columns import normalize_columns as shared_columns
from dagnet.python_nodes.models import SourceColumnEntry as SharedColumn
from dagnet.python_nodes.types import PythonNodeColumnSpec

from sqlbuild._native import SourceColumnEntry
from sqlbuild.python_nodes.types import LoaderColumnSpec


def normalize_columns(
    columns: Sequence[LoaderColumnSpec | PythonNodeColumnSpec | SourceColumnEntry],
) -> tuple[SourceColumnEntry, ...]:
    return cast(
        tuple[SourceColumnEntry, ...],
        shared_columns(
            columns=cast(Sequence[PythonNodeColumnSpec | SharedColumn], columns),
            column_class=cast(type[SharedColumn], SourceColumnEntry),
        ),
    )
