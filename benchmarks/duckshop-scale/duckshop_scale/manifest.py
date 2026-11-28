"""The checksum line checksum.txt records, over DuckShop 10K's manifest of file hashes."""

from __future__ import annotations

import hashlib

from duckshop10k.manifest import manifest

from duckshop_scale import GENERATOR_VERSION


def checksum_line(files: dict[str, str]) -> str:
    digest = hashlib.sha256(manifest(files).encode("utf-8")).hexdigest()
    return f"generator {GENERATOR_VERSION} files {len(files)} sha256 {digest}\n"
