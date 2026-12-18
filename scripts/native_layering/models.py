"""Native layering policy models."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class NativeLayers:
    """Declared crate order, PyO3 crates, polyglot floor, and core and product crate prefixes."""

    order: tuple[str, ...]
    python_boundary: tuple[str, ...]
    polyglot_floor: str
    core_prefix: str = ""
    product_prefix: str = ""
