"""Load session errors."""


class LoadSessionError(Exception):
    """Raised when a session can't take what SQLLoad asks of its warehouse."""


class LoadPrivilegeError(Exception):
    """Raised when the warehouse refuses a load's statement for the privileges of its role."""

    def __init__(self, *, refusal: str, identity: str, table: str | None, statement: str) -> None:
        self.refusal: str = refusal
        self.identity: str = identity
        self.table: str | None = table
        self.statement: str = statement
        lines: list[str] = [refusal, f"  {identity}"]
        lines.extend([f"  table: {table}"] if table is not None else [])
        lines.append(f"  statement: {statement}")
        lines.append(
            "  Loads write through the target's `loader_connection`, or its `connection` when "
            "it sets none. Set `loader_connection` to a connection whose role can write this table."
        )
        super().__init__("\n".join(lines))
