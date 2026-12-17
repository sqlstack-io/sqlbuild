"""Native layering policy models."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class NativeLayers:
    """Declared crate order, the crates allowed PyO3, the first crate allowed polyglot, and the
    name prefixes of the domain-agnostic core crates and the product crates they must not reach.
    """

    order: tuple[str, ...]
    python_boundary: tuple[str, ...]
    polyglot_floor: str
    core_prefix: str = ""
    product_prefix: str = ""
