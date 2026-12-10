"""Table and column comments written with `COMMENT ON`."""

from __future__ import annotations

from typing import Any, cast

from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import RelationComments


class CommentOnMixin:
    """Write model, snapshot and seed descriptions as `COMMENT ON` table and column comments."""

    def supports_warehouse_comments(self) -> bool:
        return True

    def render_relation_comments(
        self, *, destination: str, comments: RelationComments
    ) -> tuple[str, ...]:
        """`COMMENT ON` statements giving `destination` these comments; NULL ones only on clears."""

        adapter: Any = cast(Any, self)
        kind: str = "VIEW" if comments.is_view else "TABLE"
        statements: list[str] = []
        if comments.table is not None or comments.clears:
            table_text: str = _literal(adapter=adapter, text=comments.table)
            statements.append(f"COMMENT ON {kind} {destination} IS {table_text}")
        column: str
        text: str | None
        for column, text in comments.columns:
            if text is not None or comments.clears:
                statements.append(
                    f"COMMENT ON COLUMN {destination}.{adapter.render_exact_identifier(column)} "
                    f"IS {_literal(adapter=adapter, text=text)}"
                )
        return tuple(statements)

    def write_relation_comments(
        self,
        *,
        connection: Any,
        database: str | None,
        schema: str | None,
        name: str,
        comments: RelationComments,
        statement_recorder: StatementRecorder,
    ) -> None:
        """Send the comment statements for relation `name` in one transaction."""

        adapter: Any = cast(Any, self)
        statements: tuple[str, ...] = self.render_relation_comments(
            destination=adapter.render_qualified_name(database=database, schema=schema, name=name)
            or name,
            comments=comments,
        )
        if not statements:
            return
        statement_recorder.record_many(statements)
        with adapter.transaction(connection):
            statement: str
            for statement in statements:
                adapter.execute(connection=connection, sql=statement)


def _literal(*, adapter: Any, text: str | None) -> str:
    return "NULL" if text is None else adapter._quote_sql_string(text)
