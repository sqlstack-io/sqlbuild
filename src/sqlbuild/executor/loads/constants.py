"""The code a load whose plan leaves out a source's table fails with, and the keys sinks read."""

MISSING_LOAD_TABLE_CODE: str = "S304"
PLAN_ERRORS_HEADING: str = "Errors ("
ATTACH_KEY: str = "attach"
ATTACH_PATH_KEY: str = "path"
TOKEN_KEY: str = "token"
TOKEN_PARAMETER_PATTERN: str = r"(motherduck_token=)[^&\s'\"]*"
REDACTED: str = "***"
