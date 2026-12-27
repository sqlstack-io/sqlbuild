"""Thresholds, places and token shapes of the DagNet copy check."""

from __future__ import annotations

import re

from scripts.dagnet_copies.models import Language
from scripts.dagnet_copies.types import Mark

UI: Language = Language(
    name="ui",
    shingle=6,
    min_tokens=60,
    min_similarity=0.9,
    min_size_ratio=0.75,
    ignored=frozenset(),
)
UI_SAME_NAME_SIMILARITY: float = 0.7
UI_IMPORT: re.Pattern[str] = re.compile(
    r"import\s*\{([^{}]+)\}\s*from\s*['\"]@sqlstack/(?:dagnet-ui|ui-kit)/[^'\"]+['\"]"
)
UI_FORWARD: re.Pattern[str] = re.compile(
    r"export\s+const\s+(\w+)\s*=\s*\(\s*(\w+)\s*(?::[^(),;]+)?\)\s*"
    r"(?::[^=;]+)?=>\s*(\w+)\(\s*\2\s*\)\s*;"
)
RUST_TRAIT_METHODS_EVERY_HOST_WRITES: frozenset[str] = frozenset({"register", "as_str", "fmt"})
RUST: Language = Language(
    name="rust",
    shingle=8,
    min_tokens=150,
    min_similarity=0.75,
    min_size_ratio=0.75,
    ignored=RUST_TRAIT_METHODS_EVERY_HOST_WRITES,
)

RUST_WRAPPING: frozenset[str] = frozenset({"Ok", "return", "(", ")", "{", "}", ",", ";"})
RUST_MIN_BODY_SHINGLES: int = 75

ALLOWED: str = "scripts/dagnet_copies/allowed.toml"
ALLOWED_FIELDS: tuple[str, ...] = ("path", "function", "reason")
ALLOWED_TABLE: str = "allowed"

SQLBUILD_UI: str = "ui/src"
SQLBUILD_CRATES: str = "crates"
DAGNET_UI: tuple[str, ...] = ("ui/packages/dagnet-ui/src", "ui/packages/ui-kit/src")
DAGNET_PREFIX: str = "dagnet/"
DAGNET_SOURCE: str = "git+https://github.com/sqlstack-io/dagnet"
CRATE_MANIFEST_DEPTH: int = 2
UI_SUFFIXES: tuple[str, ...] = (".ts", ".svelte")
RUST_SUFFIXES: tuple[str, ...] = (".rs",)
SKIPPED_SUFFIXES: tuple[str, ...] = (".test.ts", ".d.ts")
SKIPPED_DIRECTORIES: frozenset[str] = frozenset({"tests", "mock", "fixtures", "node_modules"})
RUST_SUFFIX: str = ".rs"
SVELTE_SUFFIX: str = ".svelte"

MINHASH_BINS: int = 24
MINHASH_BAND: int = 2
HASH_BYTES: int = 8
HASH_SPACE: int = 1 << (8 * HASH_BYTES)
ARROW_LOOKAHEAD: int = 60

TS_KEYWORDS: frozenset[str] = frozenset(
    "const let var function return if else for while do of in new await async export "
    "import type interface class extends implements true false null undefined this "
    "break continue switch case default try catch finally throw typeof instanceof "
    "void as readonly keyof satisfies".split()
)
RUST_KEYWORDS: frozenset[str] = frozenset(
    "as async await break const continue crate dyn else enum extern false fn for if "
    "impl in let loop match mod move mut pub ref return self Self static struct "
    "super trait true type unsafe use where while Some None Ok Err".split()
)
PUNCTUATION: str = r"=>|->|::|==|!=|<=|>=|&&|\|\||\?\?|\.\.|[{}()\[\];,.<>=!+\-*/%&|?:#@^~]"
TS_TOKEN: re.Pattern[str] = re.compile(
    r"//[^\n]*|/\*[\s\S]*?\*/"
    r"|(?P<literal>\"(?:\\.|[^\"\\\n])*\"|'(?:\\.|[^'\\\n])*'|`(?:\\[\s\S]|[^`\\])*`)"
    r"|(?P<word>[A-Za-z_$][\w$]*)|(?P<number>\d[\w.]*)|(?P<mark>" + PUNCTUATION + ")"
)
RUST_TOKEN: re.Pattern[str] = re.compile(
    r"//[^\n]*|/\*[\s\S]*?\*/"
    r"|(?P<literal>b?r(?P<hashes>#*)\"[\s\S]*?\"(?P=hashes)|b?\"(?:\\[\s\S]|[^\"\\])*\"|b?'(?:\\.|[^'\\\n])')"
    r"|(?P<lifetime>'[A-Za-z_]\w*)|(?P<word>[A-Za-z_]\w*)|(?P<number>\d[\w.]*)|(?P<mark>"
    + PUNCTUATION
    + ")"
)
SVELTE_SCRIPT: re.Pattern[str] = re.compile(r"<script[^>]*>([\s\S]*?)</script>")

OPENERS: frozenset[str] = frozenset({Mark.OPEN_PARENTHESIS, Mark.OPEN_BRACKET})
CLOSERS: frozenset[str] = frozenset({Mark.CLOSE_PARENTHESIS, Mark.CLOSE_BRACKET})
TYPE_BLOCK_AFTER: frozenset[str] = frozenset(
    {Mark.TYPE_COLON, Mark.TYPE_OPEN, Mark.COMMA, Mark.UNION, Mark.INTERSECTION, Mark.ARROW}
)
ARROW_STOPS: frozenset[str] = frozenset({Mark.STATEMENT_END, Mark.OPEN_BLOCK})
