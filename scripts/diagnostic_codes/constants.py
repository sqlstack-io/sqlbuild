"""Stable diagnostic code check constants."""

from __future__ import annotations

import re

from scripts.diagnostic_codes.models import SharedCode
from scripts.diagnostic_codes.types import SharedCodeKind

CODE_PATTERN: re.Pattern[str] = re.compile(r"[A-Z]\d{3}")
RUST_CONSTANT_PATTERN: re.Pattern[str] = re.compile(
    r"\bconst\s+(?P<name>[A-Z_][A-Z0-9_]*)\s*:\s*&(?:'static\s+)?str\s*=\s*"
    r"\"(?P<code>[A-Z]\d{3})\"\s*;"
)
DOCS_ROW_PATTERN: re.Pattern[str] = re.compile(r"^\|\s*`(?P<code>[A-Z]\d{3})`\s*\|")
FENCE: str = "```"
NEWLINE: str = "\n"

PYTHON_ROOTS: tuple[str, ...] = ("src/sqlbuild", "src/dagnet")
RUST_ROOT: str = "crates"
DOCS_ROOT: str = "website/src/content/docs"
DOCS_SUFFIXES: tuple[str, ...] = (".md", ".mdx")
RUST_TEST_DIRECTORY: str = "tests"
RUST_TEST_MODULE: str = "tests.rs"

SHARED_CODES: dict[str, SharedCode] = {
    "A701": SharedCode(
        kind=SharedCodeKind.CLASH,
        names=frozenset({"DUCKDB_MISSING_DATABASE_CODE", "VERSION_TOO_OLD_CODE"}),
    ),
    "B000": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset(
            {
                "BINDING_UNKNOWN_TABLE_INTERNAL_CODE",
                "UNKNOWN_TABLE_CODE",
                "UNKNOWN_TABLE_INTERNAL_CODE",
            }
        ),
    ),
    "B002": SharedCode(
        kind=SharedCodeKind.MIRROR, names=frozenset({"RECOVERED_CODE", "UNKNOWN_COLUMN_CODE"})
    ),
    "B300": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset({"MISSING_TARGET_COLUMN_CODE", "UNKNOWN_COLUMN_REFERENCE_CODE"}),
    ),
    "B301": SharedCode(
        kind=SharedCodeKind.MIRROR, names=frozenset({"AUDIT_TYPE_CODE", "TYPE_MISMATCH_CODE"})
    ),
    "C216": SharedCode(
        kind=SharedCodeKind.CLASH, names=frozenset({"ORPHAN_FACTORY_CODE", "SOURCE_CONFLICT_CODE"})
    ),
    "C238": SharedCode(
        kind=SharedCodeKind.CLASH,
        names=frozenset({"ARGUMENT_CODE", "SNAPSHOT_DENIED_CODE", "STALE_REQUIRES_STATE_CODE"}),
    ),
    "C261": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset({"WAREHOUSE_ERROR_CODE", "WAREHOUSE_NAME_ERROR_CODE"}),
    ),
    "C417": SharedCode(
        kind=SharedCodeKind.CLASH,
        names=frozenset(
            {
                "ITEM_TIMEOUT_CODE",
                "ItemTimeoutError.code",
                "SnowflakeCancellationError.code",
                "TIMEOUT_CODE",
            }
        ),
    ),
    "C503": SharedCode(
        kind=SharedCodeKind.CLASH,
        names=frozenset({"CONFIRMATION_CODE", "INCOMPLETE_USAGE_CODE", "UNKNOWN_VIEW_CODE"}),
    ),
    "C682": SharedCode(
        kind=SharedCodeKind.CLASH, names=frozenset({"MISSING_RELATION_CODE", "SELECTION_CODE"})
    ),
    "C954": SharedCode(
        kind=SharedCodeKind.MIRROR, names=frozenset({"MOVE_FILE_ERROR_CODE", "TARGET_ERROR_CODE"})
    ),
    "D012": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset({"MISSING_SECRET_CODE", "MISSING_SECRET_ERROR_CODE"}),
    ),
    "E201": SharedCode(
        kind=SharedCodeKind.MIRROR, names=frozenset({"UNKNOWN_COLUMN", "UNKNOWN_COLUMN_CODE"})
    ),
    "E202": SharedCode(
        kind=SharedCodeKind.MIRROR, names=frozenset({"UNKNOWN_FUNCTION", "UNKNOWN_FUNCTION_CODE"})
    ),
    "I000": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset({"DagsterIntegrationError.code", "RiversIntegrationError.code"}),
    ),
    "I001": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset({"DagsterDependencyError.code", "RiversDependencyError.code"}),
    ),
    "I002": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset({"DagsterDagInputError.code", "RiversDagInputError.code"}),
    ),
    "I003": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset({"DagsterProjectPrepareError.code", "RiversProjectPrepareError.code"}),
    ),
    "K011": SharedCode(
        kind=SharedCodeKind.CLASH,
        names=frozenset({"DYNAMIC_OUTPUT_NOT_PROVEN_CODE", "PROMOTION_CONFLICT_CODE"}),
    ),
    "N005": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset({"BUILD_SOURCE_FRESHNESS_BLOCKED_CODE", "SOURCE_FRESHNESS_BLOCKED_CODE"}),
    ),
    "N009": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset({"BUILD_FINGERPRINTS_UNRECORDED_CODE", "FINGERPRINTS_UNRECORDED_CODE"}),
    ),
    "N013": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset({"BUILD_RETENTION_UNRECONCILED_CODE", "RETENTION_UNRECONCILED_CODE"}),
    ),
    "P001": SharedCode(
        kind=SharedCodeKind.CLASH, names=frozenset({"SYNTAX_ERROR_CODE", "UNKNOWN_CODE"})
    ),
    "P003": SharedCode(
        kind=SharedCodeKind.CLASH, names=frozenset({"ANALYSIS_CONFLICT_CODE", "RESERVED_NAME_CODE"})
    ),
    "P009": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset({"OPT_OUT_CODE", "UNNEEDED_SQL_ANALYSIS_OPT_OUT_CODE"}),
    ),
    "P013": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset({"HELPER_REFERENCE_CODE", "SQL_TEST_HELPER_REFERENCE_CODE"}),
    ),
    "S000": SharedCode(
        kind=SharedCodeKind.CLASH,
        names=frozenset({"NODE_SET_CODE", "PLANNER_DEFAULT_CODE", "PYTHON_TESTS_INPUT_CODE"}),
    ),
    "S001": SharedCode(
        kind=SharedCodeKind.CLASH,
        names=frozenset({"EMPTY_SELECTOR_CODE", "SEED_LOAD_FAILED_CODE", "UNKNOWN_TARGET"}),
    ),
    "S002": SharedCode(
        kind=SharedCodeKind.CLASH,
        names=frozenset({"MISPLACED_MARKER_CODE", "SEED_ENTRY_MISSING_CODE", "UNQUALIFIED_TARGET"}),
    ),
    "S003": SharedCode(
        kind=SharedCodeKind.CLASH, names=frozenset({"DUPLICATE_DECLARATION", "PATH_SELECTOR_CODE"})
    ),
    "S006": SharedCode(
        kind=SharedCodeKind.CLASH,
        names=frozenset({"EMPTY_VALUE_CODE", "INACCESSIBLE_CODE", "INACCESSIBLE_DECLARATION_CODE"}),
    ),
    "S007": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset(
            {
                "SELECTION_CODE",
                "UNKNOWN_NAME_CODE",
                "UNKNOWN_SELECTOR_CODE",
                "UNKNOWN_SELECTOR_ERROR_CODE",
            }
        ),
    ),
    "S008": SharedCode(
        kind=SharedCodeKind.CLASH,
        names=frozenset({"UNKNOWN_CASE_CODE", "UNKNOWN_TAG_CODE"}),
    ),
    "S011": SharedCode(
        kind=SharedCodeKind.CLASH,
        names=frozenset({"INVALID_PROSPECTIVE_PATH", "PATH_BETWEEN_CODE"}),
    ),
    "S012": SharedCode(
        kind=SharedCodeKind.MIRROR, names=frozenset({"PATH_ROOT_CODE", "UNKNOWN_ROOT_CODE"})
    ),
    "S013": SharedCode(
        kind=SharedCodeKind.CLASH,
        names=frozenset({"INCOMPLETE_USAGE", "UNIT_TEST_CODE", "UNIT_TEST_SELECTOR_CODE"}),
    ),
    "S302": SharedCode(
        kind=SharedCodeKind.CLASH,
        names=frozenset(
            {
                "CURSOR_INPUT_COLUMN_ERROR_CODE",
                "LINEAGE_INPUT_ERROR_CODE",
                "WATERMARK_CONTRACT_CODE",
            }
        ),
    ),
    "T003": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset({"EXPECTATIONS_FAILED_CODE", "SQL_TEST_ASSERTION_FAILED_CODE"}),
    ),
    "T007": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset({"CANNOT_RUN_LOCALLY_CODE", "LocalRunRefusedError.code"}),
    ),
    "X000": SharedCode(
        kind=SharedCodeKind.CLASH,
        names=frozenset({"ExecutorInputError.code", "RUN_UNKNOWN_FAILED_CODE"}),
    ),
}
