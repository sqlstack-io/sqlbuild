"""Where SQLBuild pins SQLBabel: the Python package and the Rust crates of one release."""

PYPROJECT_FILE: str = "pyproject.toml"
CARGO_FILE: str = "Cargo.toml"
CARGO_LOCK_FILE: str = "Cargo.lock"
PACKAGE_NAME: str = "sqlbabel"
EXACT_PIN: str = "=="
SQLBABEL_GIT: str = "https://github.com/sqlstack-io/sqlbabel.git"
# Crates of SQLBabel and of SQLQuack, its retired predecessor, whatever source a lock entry names.
CRATE_PREFIXES: tuple[str, ...] = ("sqlbabel", "sqlquack")
TAG_PREFIX: str = "v"
PEELED_SUFFIX: str = "^{}"
TAGS_REF_PREFIX: str = "refs/tags/"
