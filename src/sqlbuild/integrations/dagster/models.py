"""Dagster integration runtime models."""

from __future__ import annotations

import os

from sqlbuild.integrations.dagster.exceptions import DagsterProjectPrepareError
from sqlbuild.integrations.models import SqlBuildDagProject


class SqlBuildProject(SqlBuildDagProject):
    """SQLBuild project paths and artifact preparation settings."""

    prepare_error = DagsterProjectPrepareError

    def prepare_if_dev(self) -> None:
        """Generate the DAG artifact when running under Dagster local development."""

        if os.getenv("DAGSTER_IS_DEV_CLI"):
            self.prepare()
