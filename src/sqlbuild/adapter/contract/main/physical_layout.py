"""The table layout block a target applies, from the table config the executor passes."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.constants import PHYSICAL_STORAGE_CONFIG_KEY


def physical_layout(config: dict[str, Any] | None) -> dict[str, Any]:
    """The fields of the model's layout block for this adapter, or none."""

    return dict((config or {}).get(PHYSICAL_STORAGE_CONFIG_KEY) or {})
