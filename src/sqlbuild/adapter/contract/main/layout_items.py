"""The expressions or columns of a table layout field."""

from __future__ import annotations

from typing import Any, cast


def layout_items(value: object) -> list[str]:
    """The non-blank items of a layout field written as one string or a list of them."""

    items: list[object] = [value] if isinstance(value, str) else list(cast(Any, value) or ())
    texts: list[str] = [str(item).strip() for item in items]
    return [text for text in texts if text]
