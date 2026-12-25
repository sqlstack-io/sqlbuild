"""Open a ClickHouse client with SQLBuild's session settings, without loading the full adapter."""

from __future__ import annotations

from collections import Counter
from typing import Any
from urllib.parse import parse_qsl, unquote, urlparse

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapters.clickhouse.classes.clickhouse_connection import _ClickHouseConnection
from sqlbuild.adapters.clickhouse.constants import (
    CONNECT_TIMEOUT_OPTION,
    CONNECTION_OPTION_KEYS,
    DEFAULT_CONNECT_TIMEOUT_SECONDS,
    DEFAULT_HOST,
    DEFAULT_HTTP_PORT,
    DEFAULT_HTTPS_PORT,
    DEFAULT_SESSION_SETTINGS,
    DEFAULT_USER,
    DSN_ADDRESS_START,
    DSN_CODE,
    DSN_FALSE_WORDS,
    DSN_OPTION,
    DSN_QUERY_KEY_IS_WHOLE_NUMBER,
    DSN_TRUE_WORDS,
    DSN_USER_END,
    LOCKED_SETTING_CODE,
    MINIMUM_SERVER_VERSION,
    PASSWORD_OPTION,
    PLAIN_DSN_SCHEME,
    READONLY_CLIENT_ERROR,
    READONLY_SETTING,
    SECURE_DSN_SCHEME,
    SECURE_OPTION,
    SESSION_SETTINGS,
    SETTING_CONFLICT_CODE,
    SETTINGS_LOCKED_READONLY,
    TIMEOUT_OPTIONS,
    TLS_PORTS,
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
    config = _with_dsn(config)
    secure: bool = bool(config.get(SECURE_OPTION, False))
    user_settings: dict[str, object] = dict(config.get("settings") or {})
    pinned: dict[str, object] = _session_settings(user_settings)
    settings: dict[str, object] = (
        user_settings if settings_if_allowed else {**DEFAULT_SESSION_SETTINGS, **pinned}
    )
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

    dropped_defaults: set[str] = {
        READONLY_CLIENT_ERROR.format(name=name)
        for name in settings.keys() - pinned.keys()
        if not settings_if_allowed
    }
    try:
        client: Any = create_client()
    except ProgrammingError as error:
        if str(error) not in dropped_defaults:
            _refuse_locked_settings(client_options=client_options, settings=settings)
            raise
        client_options["settings"] = pinned
        try:
            client = create_client()
        except ProgrammingError:
            _refuse_locked_settings(client_options=client_options, settings=pinned)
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
    return {**defaults, **{key: value for key, value in given.items() if value is not None}}


def _with_dsn(config: dict[str, Any]) -> dict[str, Any]:
    """`config` with the keys it doesn't set taken from its `dsn`, read as SQLLoad reads it."""

    if DSN_OPTION not in config:
        return config
    text: str = str(config[DSN_OPTION])
    dsn: Any = urlparse(text)
    if dsn.scheme not in (PLAIN_DSN_SCHEME, SECURE_DSN_SCHEME):
        raise AdapterUserError(
            message=f"ClickHouse dsn starts with {dsn.scheme!r}",
            code=DSN_CODE,
            help=(
                f"Write it as {PLAIN_DSN_SCHEME}://user:password@host:port/database, "
                f"or {SECURE_DSN_SCHEME}:// for HTTPS."
            ),
        )
    if DSN_USER_END in text.partition(DSN_ADDRESS_START)[2] and DSN_USER_END not in dsn.netloc:
        raise AdapterUserError(
            message="ClickHouse dsn has an @ after its host",
            code=DSN_CODE,
            help="Percent-encode / # ? @ and : in its user and password.",
        )
    try:
        port: int | None = dsn.port
    except ValueError as error:
        raise AdapterUserError(
            message="ClickHouse dsn has an invalid port", code=DSN_CODE
        ) from error
    if (dsn.username or dsn.password) and not dsn.hostname:
        raise AdapterUserError(message="ClickHouse dsn names a user but no host", code=DSN_CODE)
    pairs: list[tuple[str, str]] = parse_qsl(dsn.query, keep_blank_values=True)
    counts: Counter[str] = Counter(key for key, _ in pairs)
    repeated: list[str] = sorted(key for key, count in counts.items() if count > 1)
    if repeated:
        raise AdapterUserError(
            message=f"ClickHouse dsn sets {', '.join(repeated)} more than once", code=DSN_CODE
        )
    queried: dict[str, Any] = {key: _query_value(key=key, text=value) for key, value in pairs}
    given_user: bool = USER_OPTION in config or USERNAME_OPTION in config
    if dsn.password and given_user and not config.get(PASSWORD_OPTION):
        user: Any = config.get(USERNAME_OPTION, config.get(USER_OPTION))
        if str(user) != unquote(dsn.username or ""):
            raise AdapterUserError(
                message=(
                    "ClickHouse dsn holds a password for its own user, "
                    "but the connection sets another user"
                ),
                code=USER_PAIR_CODE,
                help="Set that user's password, or take the user from the dsn too.",
            )
    database: str = unquote(dsn.path.lstrip("/").split("/")[0])
    address: dict[str, Any] = {
        "host": dsn.hostname or None,
        "port": port,
        USER_OPTION: None if given_user else unquote(dsn.username or "") or None,
        PASSWORD_OPTION: None if dsn.password is None else unquote(dsn.password),
        "database": database or None,
    }
    if SECURE_OPTION not in queried and (dsn.scheme == SECURE_DSN_SCHEME or port in TLS_PORTS):
        queried[SECURE_OPTION] = True
    from_dsn: dict[str, Any] = {
        key: value for key, value in {**address, **queried}.items() if value is not None
    }
    own: dict[str, Any] = {key: value for key, value in config.items() if key != DSN_OPTION}
    return {**from_dsn, **own}


def _query_value(*, key: str, text: str) -> bool | int:
    """Dsn query key `key` with value `text` as its connection key's value, or why it can't be."""

    if key not in DSN_QUERY_KEY_IS_WHOLE_NUMBER:
        raise AdapterUserError(
            message=f"ClickHouse dsn sets {key!r}, which SQLBuild doesn't read from a dsn",
            code=DSN_CODE,
            help="Set it as its own key, or use one of "
            + ", ".join(DSN_QUERY_KEY_IS_WHOLE_NUMBER)
            + ".",
        )
    if DSN_QUERY_KEY_IS_WHOLE_NUMBER[key]:
        try:
            return int(text)
        except ValueError as error:
            raise AdapterUserError(
                message=f"ClickHouse dsn sets {key} = {text!r}, which is not a whole number",
                code=DSN_CODE,
            ) from error
    if text.lower() in DSN_TRUE_WORDS:
        return True
    if text.lower() in DSN_FALSE_WORDS:
        return False
    raise AdapterUserError(
        message=f"ClickHouse dsn sets {key} = {text!r}, which is not true or false",
        code=DSN_CODE,
    )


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
