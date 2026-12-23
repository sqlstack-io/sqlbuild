"""Load codes and keys: a plan missing a source's table, sink keys, a cancelled sink."""

MISSING_LOAD_TABLE_CODE: str = "S304"
LOAD_LISTED_LATER: str = "files listed once the Python it depends on has run"
PLAN_ERRORS_HEADING: str = "Errors ("
ATTACH_KEY: str = "attach"
ATTACH_PATH_KEY: str = "path"
TOKEN_KEY: str = "token"
TOKEN_PARAMETER_PATTERN: str = r"(motherduck_token=)[^&\s'\"]*"
REDACTED: str = "***"
LOAD_CANCELLED: str = "the load was cancelled"
NO_WINDOW: tuple[tuple[None, None], tuple[None, None]] = ((None, None), (None, None))
SINK_CANCELLED: str = "cancelled after {rows} rows"
SINK_COLLISIONS_UNCHECKED: str = (
    "warning: could not check whether two sinks resolve to one table ({error}); "
    "each sink delivers as planned\n"
)
SINK_COLLISION: str = (
    "sink '{sink}' delivers to {destination}, as sink '{other}' does once their connections "
    "resolve them, and two sinks never write one destination; neither delivers"
)
SINK_COLLISION_HELP: str = (
    "give each sink its own table, or rename or drop the existing table both resolve to"
)
SINK_SPELLING_COLLISION: str = (
    "sink '{sink}' (table {spelled}) plans {table} and sink '{other}' (table {other_spelled}) "
    "plans {other_table} on one connection, but a load writes into an existing table whose name "
    "matches its table ignoring case, so whichever delivers first would take the other's rows; "
    "neither delivers"
)
SINK_SPELLING_COLLISION_HELP: str = "give the sinks table names that differ by more than case"
