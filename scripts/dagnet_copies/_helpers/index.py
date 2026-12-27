"""Compare whole functions by Jaccard similarity and embedded Rust helpers by body coverage."""

from __future__ import annotations

import hashlib
from collections import Counter, defaultdict

from scripts.dagnet_copies.constants import (
    HASH_BYTES,
    HASH_SPACE,
    MINHASH_BAND,
    MINHASH_BINS,
    RUST,
    RUST_MIN_BODY_SHINGLES,
    RUST_WRAPPING,
    UI,
    UI_SAME_NAME_SIMILARITY,
)
from scripts.dagnet_copies.models import Copy, Function, Language
from scripts.dagnet_copies.types import Mark


def shingles(*, tokens: tuple[str, ...], size: int) -> frozenset[int]:
    """Runs of `size` consecutive tokens, each as a stable BLAKE2b hash."""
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
        shingles(tokens=function.tokens, size=language.shingle) for function in originals
    ]
    buckets: defaultdict[tuple[int, ...], list[int]] = defaultdict(list)
    for position, hashes in enumerate(original_shingles):
        for band in _bands(hashes):
            buckets[band].append(position)
    copies: list[Copy] = []
    for function in ours:
        if not eligible(function):
            continue
        hashes: frozenset[int] = shingles(tokens=function.tokens, size=language.shingle)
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
    if language == RUST:
        matched: set[Function] = {copy.copy for copy in copies}
        remaining: list[Function] = [f for f in ours if eligible(f) and f not in matched]
        copies.extend(_embedded(ours=remaining, originals=originals))
    return copies


def _body(function: Function) -> frozenset[int]:
    """Distinct Rust shingles after the signature, without result and block wrapping."""
    start: int = function.tokens.index(Mark.OPEN_BLOCK) + 1
    tokens: tuple[str, ...] = tuple(t for t in function.tokens[start:] if t not in RUST_WRAPPING)
    return shingles(tokens=tokens, size=RUST.shingle)


def _embedded(*, ours: list[Function], originals: list[Function]) -> list[Copy]:
    """Find helpers inside larger functions, where extra code can hide all shared MinHash bands."""
    index: defaultdict[int, list[int]] = defaultdict(list)
    sizes: dict[int, int] = {}
    for position, original in enumerate(originals):
        body: frozenset[int] = _body(original)
        if len(body) < RUST_MIN_BODY_SHINGLES:
            continue
        sizes[position] = len(body)
        for token in body:
            index[token].append(position)
    copies: list[Copy] = []
    for function in ours:
        counts: Counter[int] = Counter()
        for token in _body(function):
            counts.update(index.get(token, ()))
        if not counts:
            continue
        best: int = max(counts, key=lambda i: (counts[i] / sizes[i], -i))
        coverage: float = counts[best] / sizes[best]
        if coverage >= RUST.min_similarity:
            copies.append(Copy(copy=function, original=originals[best], similarity=coverage))
    return copies
