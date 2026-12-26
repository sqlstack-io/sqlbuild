"""Records of the DagNet copy check."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True, slots=True)
class Language:
    """How one language's functions are compared."""

    name: str
    shingle: int
    min_tokens: int
    min_similarity: float
    min_size_ratio: float
    ignored: frozenset[str]


@dataclass(frozen=True, slots=True)
class Function:
    """One function: where it is, its name, and its normalised tokens."""

    path: str
    name: str
    tokens: tuple[str, ...]


@dataclass(frozen=True, slots=True)
class Copy:
    """A SQLBuild function and the DagNet function it nearly matches."""

    copy: Function
    original: Function
    similarity: float

    def describe(self) -> str:
        """One line naming both functions and how alike they are."""
        return (
            f"{self.copy.path} {self.copy.name} copies DagNet's {self.original.path} "
            f"{self.original.name} ({self.similarity:.2f})"
        )


@dataclass(frozen=True, slots=True)
class Allowed:
    """A reviewed copy SQLBuild keeps."""

    path: str
    function: str
    reason: str
