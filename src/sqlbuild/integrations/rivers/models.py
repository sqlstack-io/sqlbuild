"""Rivers integration runtime models."""

from __future__ import annotations

import os

from sqlbuild.integrations.models import SqlBuildDagProject
from sqlbuild.integrations.rivers.constants import (
    RIVERS_DEPLOYMENT_ENVIRONMENT_VARIABLE,
    RIVERS_DEVELOPMENT_DEPLOYMENT,
)
from sqlbuild.integrations.rivers.exceptions import RiversProjectPrepareError


class SqlBuildProject(SqlBuildDagProject):
    """SQLBuild project paths and artifact preparation settings."""

    prepare_error = RiversProjectPrepareError

    def prepare_if_dev(self) -> None:
        """Generate the DAG artifact when running under Rivers local development."""

        if os.getenv(RIVERS_DEPLOYMENT_ENVIRONMENT_VARIABLE) == RIVERS_DEVELOPMENT_DEPLOYMENT:
            self.prepare()
