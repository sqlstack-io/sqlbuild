"""Public refusal of text a cast to its stored or declared type would cut or change."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.executor.run._helpers.validation.altered_text import refuse_altered_text


def refuse_text_cast_changes(
    *,
    adapter: BaseAdapter,
    connection: Any,
    qualified: str,
    columns: tuple[tuple[ColumnInfo, str], ...],
) -> None:
    """Fail naming the first column of `qualified` holding text its target type would alter."""

    return refuse_altered_text(
        adapter=adapter, connection=connection, qualified=qualified, columns=columns
    )
