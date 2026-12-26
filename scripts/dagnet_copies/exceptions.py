"""DagNet copy check failures."""


class DagnetCopiesError(RuntimeError):
    """Raised when the check can't find the DagNet checkout to compare against."""
