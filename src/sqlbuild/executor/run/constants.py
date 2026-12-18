"""Constants for model execution."""

import re

CURSOR_HOUR_DIRECTIVE: str = "%H"

RUN_PRE_HOOK_FAILED_CODE: str = "R001"
RUN_STAGING_FAILED_CODE: str = "R002"
RUN_SCHEMA_CHANGE_FAILED_CODE: str = "R003"
RUN_TYPE_ENFORCEMENT_FAILED_CODE: str = "R004"
RUN_CONTRACT_FAILED_CODE: str = "R005"
RUN_AUDIT_FAILED_CODE: str = "R006"
RUN_PROMOTION_FAILED_CODE: str = "R007"
RUN_DML_FAILED_CODE: str = "R008"
RUN_POST_HOOK_FAILED_CODE: str = "R009"
RUN_FINGERPRINT_FAILED_CODE: str = "R010"
RUN_CUSTOM_MATERIALIZATION_FAILED_CODE: str = "R011"
RUN_ROWS_OUTSIDE_WINDOW_CODE: str = "R012"
RUN_NULL_MERGE_KEY_CODE: str = "R014"
RUN_NULL_IN_NOT_NULL_COLUMN_CODE: str = "R017"
RUN_UNKNOWN_FAILED_CODE: str = "X000"

RUNTIME_CONTRACT_MISSING_DECLARATIONS_CODE: str = "K007"
RUNTIME_CONTRACT_MISSING_COLUMN_CODE: str = "K008"
RUNTIME_CONTRACT_EXTRA_COLUMN_CODE: str = "K009"
DECLARED_ORDER_ALIAS: str = "sqlbuild_declared_order"
CLOSING_SEMICOLON: re.Pattern[str] = re.compile(r";(?:\s|--[^\n]*|/\*.*?\*/)*\Z", re.DOTALL)
RUNTIME_CONTRACT_TYPE_MISMATCH_CODE: str = "K010"

SNAPSHOT_ALL_CHECK_COLUMNS: tuple[str, ...] = ("*",)
HOOK_IDENTITY_CACHE_SIZE: int = 256
TABLE_NOT_REPLACED: str = "target table not replaced"
TABLE_ALREADY_REPLACED: str = "target table already replaced"
STAGING_KEPT: str = "staging relation kept for inspection"
# How long post_run statements may run after `max_duration` stopped the build: the server clears a
# lost run's claims this long after a BigQuery deadline, so a lost worker's hook must stop by then.
POST_RUN_DEADLINE_GRACE_SECONDS: int = 300
