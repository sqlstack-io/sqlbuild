//! SQLBuild reference spellings and authored-file names read by fast lineage.

pub(crate) const REFERENCE_PREFIX: &str = "__";
pub(crate) const UDF_CALL: &str = "__udf(";
pub(crate) const PHYSICAL_RESOURCE_PREFIX: &str = "__sqlbuild_";
pub(crate) const PHYSICAL_NAME_REPLACEMENT: &str = "__";
/// Suffixes (lowercased) of the authored files the relation lineage fingerprint hashes.
pub(crate) const FINGERPRINT_SUFFIXES: &[&str] = &[".csv", ".py", ".sql", ".toml", ".yaml", ".yml"];
/// File names hashed wherever they appear, whatever their suffix.
pub(crate) const FINGERPRINT_ROOT_FILES: &[&str] = &[".gitignore", ".sqlbuildignore"];
/// Bound retained file contents while preserving parallel reads and ordered hashing.
pub(crate) const FINGERPRINT_SCAN_BATCH_SIZE: usize = 64;
/// Top-level entries the fingerprint never reads.
pub(crate) const FINGERPRINT_EXCLUDED_ROOTS: &[&str] = &[
    ".git",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    ".tox",
    ".venv",
    "node_modules",
    "target",
    "venv",
];
/// A path part excluded at any depth.
pub(crate) const FINGERPRINT_EXCLUDED_PART: &str = "__pycache__";
pub(crate) const ENVIRONMENT_MARKER: &[u8] = b"ENV:";
pub(crate) const DYNAMIC_CONTEXT_MARKER: &[u8] = b"CTX:";
/// Suffixes whose dynamic context marker makes the graph uncacheable.
pub(crate) const DYNAMIC_CONTEXT_SUFFIXES: &[&str] = &[".py", ".toml"];
pub(crate) const MISSING_ENVIRONMENT_VALUE: &str = "<missing>";
/// A name directly followed by a byte from here on makes the graph uncacheable.
pub(crate) const NON_ASCII_BYTE_START: u8 = 128;
/// The words that may follow a projected star and keep it a star, such as `* EXCLUDE (id)`.
pub(crate) const STAR_MODIFIERS: [&str; 6] =
    ["EXCLUDE", "EXCEPT", "REPLACE", "RENAME", "ILIKE", "LIKE"];
/// How sure a direct use is: its column resolved to exactly one physical relation.
pub(crate) const USE_CONFIDENCE: &str = "high";
