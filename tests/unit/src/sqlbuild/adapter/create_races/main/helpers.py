from __future__ import annotations

from collections.abc import Callable
from functools import partial

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter


def _fail(message: str) -> None:
    raise RuntimeError(message)


def _succeed() -> None:
    return None


class RaceLosingConnection:
    """A driver connection whose first statements fail with `errors`, then succeed."""

    def __init__(self, errors: tuple[str, ...]) -> None:
        self.outcomes: list[Callable[[], None]] = [*map(partial(partial, _fail), errors), _succeed]
        self.executed_sql: list[str] = []

    def execute(self, sql: str) -> None:
        self.executed_sql.append(sql)
        self.outcomes.pop(0)()


def sql_server_schema(adapter: BaseAdapter) -> str:
    return adapter.render_create_schema(database=None, schema="orders_state")[0]


def sql_server_index(adapter: BaseAdapter) -> str:
    return adapter.render_create_node_result_index_sqls(database=None, schema="orders_state")[0]


def databricks_state_table(adapter: BaseAdapter) -> str:
    return adapter.render_create_microbatch_state_table_sql(database=None, schema="orders_state")


def orders_insert(adapter: BaseAdapter) -> str:
    del adapter
    return "INSERT INTO orders_state.orders VALUES (1)"


def sql_server_create_then_insert(adapter: BaseAdapter) -> str:
    return f"{sql_server_schema(adapter)}; INSERT INTO orders_state.orders VALUES (1)"
