"""Snowflake adapter constants."""

from sqlbuild._native import SQLBUILD_QUERY_TAG_APP

MAX_STATEMENT_TIMEOUT_SECONDS: int = 604_800

BASE_TABLE_METADATA_TYPE: str = "BASE TABLE"
VIEW_RELATION_TYPE_TOKEN: str = "view"
EXTERNAL_BROWSER_AUTHENTICATOR: str = "externalbrowser"
MFA_AUTHENTICATOR: str = "username_password_mfa"
# Keeps a session's login alive through long statements and idle waits unless the project opts out.
SESSION_KEEP_ALIVE_KEY: str = "client_session_keep_alive"
OAUTH_AUTHORIZATION_CODE_AUTHENTICATOR: str = "oauth_authorization_code"
INTERACTIVE_AUTHENTICATORS: frozenset[str] = frozenset(
    {EXTERNAL_BROWSER_AUTHENTICATOR, MFA_AUTHENTICATOR, OAUTH_AUTHORIZATION_CODE_AUTHENTICATOR}
)
EXPIRED_LOGIN_ERRNO: int = 390114
TRANSACTION_START_WORDS: frozenset[str] = frozenset({"BEGIN", "START"})
TRANSACTION_END_WORDS: frozenset[str] = frozenset({"COMMIT", "ROLLBACK"})
SESSION_STATE_WORDS: frozenset[str] = frozenset({"SET", "UNSET"})
SESSION_STATE_PREFIXES: frozenset[tuple[str, str]] = frozenset(
    {("ALTER", "SESSION"), ("USE", "SECONDARY")}
)
CREATE_WORD: str = "CREATE"
TEMPORARY_OBJECT_WORDS: frozenset[str] = frozenset({"TEMP", "TEMPORARY", "VOLATILE"})
QUERY_REQUEST_PATH: str = "/queries/v1/query-request"
SECONDARY_ROLES_ALL: str = "ALL"
SECONDARY_ROLES_NONE: str = "NONE"
NUMBER_TYPE_NAME: str = "NUMBER"
STATUS_COLUMN_NAME: str = "status"
SUCCESS_STATUS_TOKENS: tuple[str, ...] = ("success", "created", "dropped")
TEXT_TYPE_NAMES: frozenset[str] = frozenset({"TEXT", "VARCHAR", "CHAR", "CHARACTER"})
TRUE_METADATA_VALUE: str = "YES"
SHOW_LIKE_ESCAPE_CHARACTER: str = "\\"
SHOW_OBJECTS_TABLE_KIND: str = "TABLE"
CURRENT_DATABASE_ATTRIBUTE: str = "_sqlbuild_current_database"
STATE_TABLE_RETENTION_DAYS: int = 90
STATE_TABLE_FALLBACK_RETENTION_DAYS: int = 1
STATE_TABLE_RETENTION_PARAMETER: str = "DATA_RETENTION_TIME_IN_DAYS"
INVALID_PARAMETER_VALUE_ERRNO: int = 1008
TEMPORARY_FUNCTION_PREFIX: str = "__sqb_test__"
USAGE_NAME_CHUNK_SIZE: int = 1_000
USAGE_UNAVAILABLE_REASON: str = (
    "cannot read SNOWFLAKE.ACCOUNT_USAGE.ACCESS_HISTORY (needs Enterprise edition and the "
    "SNOWFLAKE.GOVERNANCE_VIEWER database role; view chains also need SNOWFLAKE.OBJECT_VIEWER)"
)
CHAINS_NOT_FOLLOWED_NOTICE: str = "view chains not followed: grant SNOWFLAKE.OBJECT_VIEWER"
SQLBUILD_QUERY_TAG_FRAGMENT: str = f'"app":"{SQLBUILD_QUERY_TAG_APP}"'
SQLBUILD_RESOURCE_TAG_FRAGMENT: str = '"resource_type":'
SESSION_PARAMETERS_KEY: str = "session_parameters"
QUERY_TAG_PARAMETER: str = "QUERY_TAG"
QUERY_TAG_CHARACTERS: int = 2_000
_CLONE_IDENTIFIER: str = r'("[^"]*"|[A-Za-z_][A-Za-z0-9_$]*)'
_CLONE_NAME: str = _CLONE_IDENTIFIER + r"(\s*\.\s*" + _CLONE_IDENTIFIER + r"){0,2}"
_LEADING_COMMENTS: str = "(\\s|--[^\n]*\n|//[^\n]*\n|/\\*([^*]|\\*+[^*/])*\\*+/)*"
CLONE_STATEMENT_PATTERN: str = (
    "^"
    + _LEADING_COMMENTS
    + r"CREATE\s+(OR\s+REPLACE\s+)?((TRANSIENT|TEMPORARY|TEMP|VOLATILE|LOCAL\s+TEMPORARY|"
    r"GLOBAL\s+TEMPORARY)\s+)?(TABLE|DYNAMIC\s+TABLE|SCHEMA|DATABASE)\s+(IF\s+NOT\s+EXISTS\s+)?"
    + _CLONE_NAME
    + r"\s+CLONE\s+"
    + _CLONE_NAME
    + r'([^A-Za-z0-9_$"].*)?$'
)
DEPENDENCY_VIEW_DOMAINS: tuple[str, ...] = ("VIEW", "MATERIALIZED VIEW", "SECURE VIEW")
QUOTED_IDENTIFIER_MARK: str = '"'
NAME_SEPARATOR: str = "."
FIXED_POINT_RESULT_TYPE: str = "FIXED"
PLATFORM_DETECTION_VARIABLE: str = "SNOWFLAKE_DISABLE_PLATFORM_DETECTION"
PLATFORM_DETECTION_DISABLED: str = "true"
POLARS_DATAFRAME: str = "polars"
PYTHON_TABLE_FUNCTION_HANDLER: str = "_SqbHandler"
PANDAS_PACKAGES: tuple[str, ...] = ("pandas",)
POLARS_PACKAGES: tuple[str, ...] = ("pandas", "polars", "pyarrow")

DEFAULT_RATE_SOURCE: str = "default"
RATE_SHEET_SOURCE: str = "rate_sheet"
LIST_PRICE_SOURCE: str = "list_price"
RATE_SHEET_CURRENCY: str = "USD"
CREDIT_PRICE_CACHE_DIR: str = "cost"
CREDIT_PRICE_CACHE_FILE: str = "credit_price.json"
RATE_SHEET_SQL: str = (
    "SELECT EFFECTIVE_RATE, CURRENCY FROM SNOWFLAKE.ORGANIZATION_USAGE.RATE_SHEET_DAILY "
    "WHERE ACCOUNT_LOCATOR = CURRENT_ACCOUNT() AND SERVICE_TYPE = 'WAREHOUSE_METERING' "
    "AND USAGE_TYPE = 'compute' AND DATE >= DATEADD(day, -31, CURRENT_DATE()) "
    "ORDER BY DATE DESC LIMIT 1"
)
ACCOUNT_SQL: str = "SELECT CURRENT_ACCOUNT(), CURRENT_REGION()"
LIST_PRICE_EDITIONS: tuple[str, str, str] = ("STANDARD", "ENTERPRISE", "BUSINESS_CRITICAL")
DEFAULT_LIST_PRICE_EDITION: str = "ENTERPRISE"
FALLBACK_LIST_PRICE_REGION: str = "AWS_US_EAST_1"
LIST_PRICES: dict[str, tuple[str, str, str]] = {
    "AWS_US_EAST_1": ("2.00", "3.00", "4.00"),
    "AWS_US_EAST_2": ("2.00", "3.00", "4.00"),
    "AWS_US_WEST_2": ("2.00", "3.00", "4.00"),
    "AWS_CA_CENTRAL_1": ("2.25", "3.50", "4.50"),
    "AWS_EU_WEST_1": ("2.60", "3.90", "5.20"),
    "AWS_EU_CENTRAL_1": ("2.60", "3.90", "5.20"),
    "AWS_EU_WEST_2": ("2.70", "4.00", "5.40"),
    "AWS_AP_SOUTHEAST_1": ("2.50", "3.70", "5.00"),
    "AWS_AP_SOUTHEAST_2": ("2.75", "4.05", "5.50"),
    "AWS_AP_NORTHEAST_1": ("2.85", "4.30", "5.70"),
    "AWS_AP_SOUTH_1": ("2.00", "3.00", "4.00"),
    "AWS_SA_EAST_1": ("3.10", "4.65", "6.20"),
    "AZURE_EASTUS2": ("2.00", "3.00", "4.00"),
    "AZURE_WESTEUROPE": ("2.60", "3.90", "5.20"),
    "AZURE_JAPANEAST": ("2.85", "4.30", "5.70"),
    "GCP_US_CENTRAL1": ("2.00", "3.00", "4.00"),
}
RUN_QUERIES_SQL: str = (
    "SELECT QUERY_ID FROM TABLE(INFORMATION_SCHEMA.QUERY_HISTORY_BY_USER("
    "USER_NAME => CURRENT_USER(), RESULT_LIMIT => 1000)) "
    "WHERE EXECUTION_STATUS IN ('RUNNING', 'QUEUED', 'RESUMING_WAREHOUSE', 'BLOCKED') "
    "AND CONTAINS(QUERY_TAG, {needle})"
)
CANCEL_QUERY_SQL: str = "SELECT SYSTEM$CANCEL_QUERY({query_id})"
