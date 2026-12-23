"""Native layering policy models."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class NativeLayers:
    """Declared crate order, PyO3 crates, polyglot floor, crate prefixes and host-free modules."""

    order: tuple[str, ...]
    python_boundary: tuple[str, ...]
    polyglot_floor: str
    core_prefix: str = ""
    product_prefix: str = ""
    host_free_modules: tuple[str, ...] = ()
