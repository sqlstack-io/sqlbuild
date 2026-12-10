"""Load session errors."""


class LoadSessionError(Exception):
    """Raised when a session can't take what SQLLoad asks of its warehouse."""


class LoadPrivilegeError(Exception):
    """Raised when the warehouse refuses a load's statement for the privileges of its role."""
