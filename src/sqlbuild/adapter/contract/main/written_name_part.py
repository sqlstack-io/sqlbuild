"""How to write a relation name part that a warehouse catalog stores."""

from __future__ import annotations

import re

from sqlbuild._native import stored_column_name
from sqlbuild.adapter.contract.constants import QUOTED_IDENTIFIER_DELIMITER

_BARE_NAME: re.Pattern[str] = re.compile(r"[a-z_][a-z0-9_$]*")


def written_name_part(dialect: str | None, stored: str) -> str:
    """`stored` in lower case when an unquoted name stores as it, else in double quotes.

    On Snowflake, `ORDERS` is written `orders`, while `Orders` and `large orders` are written
    `"Orders"` and `"large orders"`, the only spellings that name them.
    """

    folded: str = stored.lower()
    if _BARE_NAME.fullmatch(folded) and stored_column_name(dialect, folded, False) == stored:
        return folded
    return f"{QUOTED_IDENTIFIER_DELIMITER}{stored}{QUOTED_IDENTIFIER_DELIMITER}"
