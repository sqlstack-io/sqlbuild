"""Why a load can't run."""


class LoadRunError(RuntimeError):
    """A load's plan leaves out tables its sources need, or SQLLoad couldn't run it."""


class SinkDestinationError(RuntimeError):
    """A sink's DuckDB destination can't be opened, or is a file the build already attaches."""
