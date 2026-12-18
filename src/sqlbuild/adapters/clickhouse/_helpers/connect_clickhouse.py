"""Open a ClickHouse client with SQLBuild's session settings, without loading the full adapter."""

from __future__ import annotations

from typing import Any
from urllib.parse import unquote, urlparse

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapters.clickhouse.classes.clickhouse_connection import _ClickHouseConnection
from sqlbuild.adapters.clickhouse.constants import (
    CONNECT_TIMEOUT_OPTION,
    CONNECTION_OPTION_KEYS,
    DEFAULT_CONNECT_TIMEOUT_SECONDS,
    DEFAULT_HOST,
    DEFAULT_HTTP_PORT,
    DEFAULT_HTTPS_PORT,
    DEFAULT_USER,
    DSN_OPTION,
    LOCKED_SETTING_CODE,
    MINIMUM_SERVER_VERSION,
    READONLY_SETTING,
    SESSION_SETTINGS,
    SETTING_CONFLICT_CODE,
    SETTINGS_LOCKED_READONLY,
    TIMEOUT_OPTIONS,
    USER_OPTION,
    USER_PAIR_CODE,
    USERNAME_OPTION,
    VERIFY_OPTION,
)


def connect_clickhouse(
    *, config: dict[str, Any], settings_if_allowed: bool = False
) -> _ClickHouseConnection:
    """A connection for `config` with SQLBuild's session settings, or only where allowed."""

    try:
        import clickhouse_connect
        from clickhouse_connect.driver.exceptions import ProgrammingError
    except ImportError as error:
        raise AdapterUserError(
            message="ClickHouse adapter requires optional dependency clickhouse-connect. "
            "Install with: pip install 'sqlbuild[clickhouse]'",
            code="A701",
        ) from error
    unknown: tuple[str, ...] = tuple(sorted(set(config) - CONNECTION_OPTION_KEYS))
    if unknown:
        raise AdapterUserError(
            message=f"ClickHouse connection has unsupported options: {', '.join(unknown)}",
            code="A702",
            help="Supported options: " + ", ".join(sorted(CONNECTION_OPTION_KEYS)),
        )
    secure: bool = bool(config.get("secure", False))
    user_settings: dict[str, object] = dict(config.get("settings") or {})
    pinned: dict[str, object] = _session_settings(user_settings)
    settings: dict[str, object] = user_settings if settings_if_allowed else pinned
    client_options: dict[str, Any] = {
        "password": str(config.get("password", "")),
        "secure": secure,
        "settings": settings,
        "autogenerate_session_id": False,
        CONNECT_TIMEOUT_OPTION: DEFAULT_CONNECT_TIMEOUT_SECONDS,
        **_address_options(config=config, secure=secure),
    }
    if VERIFY_OPTION in config:
        client_options[VERIFY_OPTION] = bool(config[VERIFY_OPTION])
    for timeout_key in TIMEOUT_OPTIONS:
        if timeout_key in config:
            client_options[timeout_key] = int(config[timeout_key])

    def create_client() -> Any:
        return clickhouse_connect.get_client(**client_options)

    try:
        client: Any = create_client()
    except ProgrammingError:
        _refuse_locked_settings(client_options=client_options, settings=settings)
        raise
    version: str = str(client.server_version)
    if _version_tuple(version) < MINIMUM_SERVER_VERSION:
        client.close()
        minimum: str = ".".join(str(part) for part in MINIMUM_SERVER_VERSION)
        raise AdapterUserError(
            message=f"ClickHouse server {version} is older than the supported {minimum}",
            code="A703",
            help=f"Upgrade the server to ClickHouse {minimum} or newer.",
        )
    if settings_if_allowed and _may_change_settings(client):
        for name, value in pinned.items():
            client.set_client_setting(name, value)
    return _ClickHouseConnection(
        client=client, interrupt_client_factory=create_client, user_settings=user_settings
    )


def _refuse_locked_settings(*, client_options: dict[str, Any], settings: dict[str, object]) -> None:
    """Raise naming each of `settings` the server locks at another value for this user."""

    import clickhouse_connect

    bare_options: dict[str, Any] = {**client_options, "settings": {}}
    try:
        bare: Any = clickhouse_connect.get_client(**bare_options)
    except Exception:
        return
    try:
        server: dict[str, Any] = dict(bare.server_settings)
        user: str = str(bare.query("SELECT currentUser()").result_rows[0][0])
    except Exception:
        return
    finally:
        bare.close()
    locked: list[str] = [
        f"{name} (locked at {server[name].value}; needs {_setting_text(value)})"
        for name, value in sorted(settings.items())
        if name in server
        and server[name].readonly
        and str(server[name].value).strip().lower() != _setting_text(value)
    ]
    if not locked:
        return
    raise AdapterUserError(
        message=f"The ClickHouse server doesn't let user {user} change " + ", ".join(locked),
        code=LOCKED_SETTING_CODE,
        help=(
            "Ask the server's admin to let this user change it (a settings profile constraint "
            "or readonly locks it), or connect as a user who may."
        ),
    )


def _address_options(*, config: dict[str, Any], secure: bool) -> dict[str, Any]:
    """Where and as whom to connect: keys `config` sets, the rest from its `dsn`, else defaults."""

    if USER_OPTION in config and USERNAME_OPTION in config:
        raise AdapterUserError(
            message="ClickHouse connection sets both user and username",
            code=USER_PAIR_CODE,
            help="Keep one of them; they name the same setting.",
        )
    user: str | None = _text(config.get(USERNAME_OPTION, config.get(USER_OPTION)))
    dsn: Any = urlparse(str(config[DSN_OPTION])) if DSN_OPTION in config else None
    if (
        dsn is not None
        and dsn.password
        and user is not None
        and user != unquote(dsn.username or "")
        and not config.get("password")
    ):
        raise AdapterUserError(
            message=(
                "ClickHouse dsn holds a password for its own user, "
                "but the connection sets another user"
            ),
            code=USER_PAIR_CODE,
            help="Set that user's password, or take the user from the dsn too.",
        )
    port: Any = config.get("port")
    given: dict[str, Any] = {
        "host": _text(config.get("host")),
        "port": None if port is None else int(port),
        "username": user,
        "database": _text(config.get("database")),
    }
    defaults: dict[str, Any] = {
        "host": DEFAULT_HOST,
        "port": DEFAULT_HTTPS_PORT if secure else DEFAULT_HTTP_PORT,
        "username": DEFAULT_USER,
    }
    if DSN_OPTION in config:
        defaults = {DSN_OPTION: str(config[DSN_OPTION])}
    return {**defaults, **{key: value for key, value in given.items() if value is not None}}


def _text(value: Any) -> str | None:
    return None if value is None else str(value)


def _may_change_settings(client: Any) -> bool:
    """Whether the session may change settings: not `readonly = 1`."""

    readonly: Any = client.server_settings.get(READONLY_SETTING)
    return readonly is None or str(readonly.value) != SETTINGS_LOCKED_READONLY


def _version_tuple(version: str) -> tuple[int, ...]:
    parts: list[int] = []
    for part in version.split(".")[:2]:
        digits: str = "".join(character for character in part if character.isdigit())
        parts.append(int(digits or 0))
    return tuple(parts)


def _session_settings(user_settings: dict[str, object]) -> dict[str, object]:
    """Merge user settings under the required ones, refusing a user value that differs."""

    conflicts: tuple[str, ...] = tuple(
        sorted(
            name
            for name, value in user_settings.items()
            if name in SESSION_SETTINGS
            and _setting_text(value) != _setting_text(SESSION_SETTINGS[name])
        )
    )
    if conflicts:
        required: str = ", ".join(f"{name} = {SESSION_SETTINGS[name]!r}" for name in conflicts)
        raise AdapterUserError(
            message=(
                "ClickHouse connection settings override settings SQLBuild requires: "
                + ", ".join(conflicts)
            ),
            code=SETTING_CONFLICT_CODE,
            help=f"Remove them from [connection.settings]; SQLBuild runs with {required}.",
        )
    return {**user_settings, **SESSION_SETTINGS}


def _setting_text(value: object) -> str:
    if isinstance(value, bool):
        return "1" if value else "0"
    return str(value).strip().lower()
