"""SQL logging entrypoint."""

import logging

from dagnet.diagnostics.main.log_sql import log_sql as _log_sql

from sqlbuild.diagnostics.main._host import diagnostic_host


def log_sql(
    *,
    logger: logging.Logger,
    sql: str,
    action: str = "execute",
    intent: str | None = None,
    query_id: str | None = None,
) -> None:
    """Log SQL passed to an adapter or connection."""

    log_result: None = _log_sql(
        diagnostic_host=diagnostic_host(),
        logger=logger,
        sql=sql,
        action=action,
        intent=intent,
        query_id=query_id,
    )
    return log_result
