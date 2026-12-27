"""Find near-copies with a MinHash index, then confirm each by exact Jaccard similarity."""

from __future__ import annotations

import hashlib
from collections import defaultdict

from scripts.dagnet_copies.constants import (
    HASH_BYTES,
    HASH_SPACE,
    MINHASH_BAND,
    MINHASH_BINS,
    UI,
    UI_SAME_NAME_SIMILARITY,
)
from scripts.dagnet_copies.models import Copy, Function, Language


def shingles(*, function: Function, size: int) -> frozenset[int]:
    """The function's runs of `size` consecutive tokens, each as a stable BLAKE2b hash."""
    tokens: tuple[str, ...] = function.tokens
    return frozenset(
        int.from_bytes(
            hashlib.blake2b(
                " ".join(tokens[i : i + size]).encode(), digest_size=HASH_BYTES
            ).digest(),
            "big",
        )
        for i in range(len(tokens) - size + 1)
    )


def _bands(hashes: frozenset[int]) -> list[tuple[int, ...]]:
    """One-permutation MinHash bins grouped into bands, leaving out bands of only empty bins."""
    bins: list[int] = [HASH_SPACE] * MINHASH_BINS
    width: int = HASH_SPACE // MINHASH_BINS
    for value in hashes:
        slot: int = min(value // width, MINHASH_BINS - 1)
        bins[slot] = min(bins[slot], value)
    bands: list[tuple[int, ...]] = []
    for start in range(0, MINHASH_BINS, MINHASH_BAND):
        band: list[int] = bins[start : start + MINHASH_BAND]
        if any(value != HASH_SPACE for value in band):
            bands.append((start, *band))
    return bands


def _candidates(
    *, hashes: frozenset[int], buckets: defaultdict[tuple[int, ...], list[int]]
) -> list[int]:
    """Positions of the originals sharing at least one band with `hashes`."""
    positions: set[int] = set()
    for band in _bands(hashes):
        positions.update(buckets.get(band, ()))
    return sorted(positions)


def near_copies(*, ours: list[Function], theirs: list[Function], language: Language) -> list[Copy]:
    """Each of `ours` that nearly matches one of `theirs`, paired with its closest match."""

    def eligible(function: Function) -> bool:
        return len(function.tokens) >= language.min_tokens and function.name not in language.ignored

    originals: list[Function] = [function for function in theirs if eligible(function)]
    original_shingles: list[frozenset[int]] = [
        shingles(function=function, size=language.shingle) for function in originals
    ]
    buckets: defaultdict[tuple[int, ...], list[int]] = defaultdict(list)
    for position, hashes in enumerate(original_shingles):
        for band in _bands(hashes):
            buckets[band].append(position)
    copies: list[Copy] = []
    for function in ours:
        if not eligible(function):
            continue
        hashes: frozenset[int] = shingles(function=function, size=language.shingle)
        best: Copy | None = None
        for position in _candidates(hashes=hashes, buckets=buckets):
            original: Function = originals[position]
            smaller, larger = sorted((len(function.tokens), len(original.tokens)))
            if smaller / larger < language.min_size_ratio:
                continue
            other: frozenset[int] = original_shingles[position]
            union: frozenset[int] = hashes | other
            similarity: float = len(hashes & other) / len(union) if union else 0.0
            threshold: float = (
                UI_SAME_NAME_SIMILARITY
                if language == UI and function.name == original.name
                else language.min_similarity
            )
            if similarity >= threshold and (best is None or similarity > best.similarity):
                best = Copy(copy=function, original=original, similarity=similarity)
        if best:
            copies.append(best)
    return copies
