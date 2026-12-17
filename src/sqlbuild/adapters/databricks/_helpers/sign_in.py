"""Choose one identity for both SQL and workspace API requests."""

from collections.abc import Callable
from typing import Any

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapters.databricks.constants import OAUTH_CLIENT_KEYS, TOKEN_KEY


def databricks_sign_in(
    *, config: dict[str, Any], hostname: str
) -> tuple[str | None, Callable[[], dict[str, str]] | None]:
    """Return a personal token or a refreshable service principal header factory."""

    if TOKEN_KEY in config and any(key in config for key in OAUTH_CLIENT_KEYS):
        raise AdapterUserError(
            message="Choose either token or client_id and client_secret for Databricks.",
            code="A203",
        )
    token: object = config.get(TOKEN_KEY)
    if isinstance(token, str) and token.strip():
        return token.strip(), None

    client_id: object = config.get("client_id")
    secret: object = config.get("client_secret")
    if (
        not isinstance(client_id, str)
        or not client_id.strip()
        or not isinstance(secret, str)
        or not secret.strip()
    ):
        raise AdapterUserError(
            message="Databricks requires a non-empty token or both client_id and client_secret.",
            code="A203",
        )
    from databricks.sdk.core import Config

    oauth: Config = Config(
        host=f"https://{hostname}",
        client_id=client_id.strip(),
        client_secret=secret,
        auth_type="oauth-m2m",
    )
    return None, oauth.authenticate
