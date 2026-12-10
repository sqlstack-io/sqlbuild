"""The ALTER TABLE actions that give a BigQuery table exactly its declared keys."""

from __future__ import annotations

from sqlbuild.adapter.contract.constants import FOREIGN_KEY_NAME_PREFIX
from sqlbuild.adapter.contract.models import DeclaredTableKeys


def declared_key_actions(
    *,
    keys: DeclaredTableKeys,
    live_primary: tuple[str, ...],
    live_foreign: frozenset[str],
) -> tuple[tuple[str, str], ...]:
    """`(what, action)` pairs: drop stale SQLBuild FKs, replace a changed PK, add missing FKs."""

    wanted: dict[str, tuple[str, str]] = {
        key.constraint_name: (
            f"foreign key ({', '.join(key.columns)}) to {key.relation}",
            f"ADD CONSTRAINT {key.constraint_name} FOREIGN KEY ({_columns(key.columns)}) "
            f"REFERENCES {key.relation}({_columns(key.fields)}) NOT ENFORCED",
        )
        for key in keys.foreign
    }
    actions: list[tuple[str, str]] = [
        (f"stale foreign key {name}", f"DROP CONSTRAINT IF EXISTS {name}")
        for name in sorted(live_foreign)
        if name.startswith(FOREIGN_KEY_NAME_PREFIX) and name not in wanted
    ]
    if [column.casefold() for column in live_primary] != [
        column.casefold() for column in keys.primary
    ]:
        if live_primary:
            actions.append(
                (f"previous primary key ({', '.join(live_primary)})", "DROP PRIMARY KEY IF EXISTS")
            )
        if keys.primary:
            actions.append(
                (
                    f"primary key ({', '.join(keys.primary)})",
                    f"ADD PRIMARY KEY ({_columns(keys.primary)}) NOT ENFORCED",
                )
            )
    actions.extend(pair for name, pair in wanted.items() if name not in live_foreign)
    return tuple(actions)


def _columns(columns: tuple[str, ...]) -> str:
    return ", ".join(f"`{column}`" for column in columns)
