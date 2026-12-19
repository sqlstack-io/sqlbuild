"""Build feature alignment check failures."""


class CargoTreeError(RuntimeError):
    """Raised when `cargo tree` fails or does not finish in time, with Cargo's stderr."""
