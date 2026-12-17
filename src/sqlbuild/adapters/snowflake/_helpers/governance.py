"""The policies and tags a Snowflake table's DDL sets on it, which a rebuild would not carry."""

from __future__ import annotations

import re

_POLICY: re.Pattern[str] = re.compile(
    r"WITH (MASKING|ROW ACCESS|PROJECTION|AGGREGATION|JOIN) POLICY (\S+?)(?=[\s,;)]|$)"
)
_TAG: re.Pattern[str] = re.compile(r"WITH TAG \(((?:[^)']|'(?:[^']|'')*')*)\)")
_HIDDEN_POLICY: str = "#unknown_policy"
_HIDDEN_TAG: str = "#UNKNOWN_TAG"


def ddl_attachments(ddl: str) -> tuple[str, ...]:
    """Each policy and tag GET_DDL lists on the table or one of its columns; GET_DDL marks one the
    role cannot see as unknown, and leaves out tags inherited from the schema or database."""

    found: list[str] = []
    line: str
    for line in ddl.splitlines():
        where: str = f" on column {_column_name(line)}" if line.startswith("\t") else ""
        kind: str
        name: str
        for kind, name in _POLICY.findall(line):
            found.append(
                f"a {kind.lower()} policy{where} this role cannot see"
                if name.lower() == _HIDDEN_POLICY
                else f"{kind.lower()} policy {name}{where}"
            )
        tags: str
        for tags in _TAG.findall(line):
            found.append(
                f"tags{where} this role cannot see"
                if _HIDDEN_TAG in tags
                else f"tags ({tags}){where}"
            )
    return tuple(found)


def _column_name(line: str) -> str:
    """The column a GET_DDL column line defines, as it spells it."""

    text: str = line.strip()
    if text.startswith('"'):
        return text[: text.index('"', 1) + 1]
    return text.split(maxsplit=1)[0]
