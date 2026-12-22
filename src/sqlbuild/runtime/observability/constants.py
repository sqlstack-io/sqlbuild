"""Producer identity for SQLBuild lifecycle events."""

from importlib.metadata import version

SQLBUILD_PRODUCER: tuple[str, str] = ("sqlbuild", version("sqlbuild"))
