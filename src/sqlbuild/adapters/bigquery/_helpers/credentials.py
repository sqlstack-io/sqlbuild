"""Resolve the source identity before applying BigQuery impersonation."""

from __future__ import annotations

import json
from typing import Any

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapters.bigquery.constants import IMPERSONATE_SERVICE_ACCOUNT, SERVICE_ACCOUNT_KEY


def bigquery_credentials(config: dict[str, Any]) -> Any | None:
    """Leave default credential discovery to the client unless impersonating."""

    path: object | None = config.get("credentials_path")
    credentials: Any | None = None
    if SERVICE_ACCOUNT_KEY in config:
        if path is not None:
            raise AdapterUserError(
                message="Set only one of credentials_path and service_account_key for BigQuery.",
                code="A103",
            )
        credentials = _inline_credentials(config[SERVICE_ACCOUNT_KEY])
    elif path is not None:
        from google.oauth2 import service_account

        credentials = service_account.Credentials.from_service_account_file(str(path))
    if IMPERSONATE_SERVICE_ACCOUNT not in config:
        return credentials
    target: object = config[IMPERSONATE_SERVICE_ACCOUNT]
    if not isinstance(target, str) or not target.strip():
        raise AdapterUserError(
            message="BigQuery impersonate_service_account requires a service account email.",
            code="A103",
        )

    from google import auth
    from google.auth import impersonated_credentials
    from google.cloud import bigquery

    if credentials is None:
        credentials, _ = auth.default(scopes=bigquery.Client.SCOPE)
    return impersonated_credentials.Credentials(
        source_credentials=credentials,
        target_principal=target.strip(),
        target_scopes=bigquery.Client.SCOPE,
    )


def _inline_credentials(value: object) -> Any:
    from google.oauth2 import service_account

    try:
        info: object = json.loads(value) if isinstance(value, str) else None
        if isinstance(info, dict):
            return service_account.Credentials.from_service_account_info(info)
    except (ValueError, TypeError, KeyError, AttributeError):
        pass
    raise AdapterUserError(
        message="BigQuery service_account_key must contain valid service account JSON.",
        code="A103",
    )
