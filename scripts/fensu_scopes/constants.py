"""Where Fensu scopes, prefixes and allow or owner entries name repository paths."""

FENSU_CONFIG: str = "fensu.toml"
POLICY_CONSTANTS: str = "scripts/fensu_policy/constants.py"
PATH_ROOTS: tuple[str, ...] = (
    ".github/",
    "benchmarks/",
    "clients/",
    "crates/",
    "deploy/",
    "scripts/",
    "src/",
    "tests/",
    "ui/",
    "website/",
)
PROSE_KEYS: frozenset[str] = frozenset({"description", "message", "reason", "remediation"})
ENTRY_NOTE_SEPARATOR: str = "="
SYMBOL_SEPARATOR: str = ":"
GLOB_CHARACTERS: tuple[str, ...] = ("*", "?", "[")
