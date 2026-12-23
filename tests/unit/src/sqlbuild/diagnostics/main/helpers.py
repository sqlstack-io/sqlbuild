"""Logging records for diagnostic host tests."""

from __future__ import annotations

import logging


def log_record(name: str) -> logging.LogRecord:
    """A debug record from logger `name`."""

    return logging.LogRecord(name, logging.DEBUG, __file__, 1, "orders loaded", None, None)
