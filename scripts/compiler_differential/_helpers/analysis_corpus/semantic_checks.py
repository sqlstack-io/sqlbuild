"""Failure cases owned by the native semantic completion lane."""

from scripts.compiler_differential._helpers.corpus.case_builder import (
    config_files,
    failure_case,
    mart_body_files,
    staging_files,
)
from scripts.compiler_differential.constants import (
    FAILURE_BASE_SOURCES,
    FAILURE_BASE_STAGING,
    FAILURE_CONFIG_PATH,
    FAILURE_MART_PATH,
    FAILURE_SOURCES_PATH,
)
from scripts.compiler_differential.models import FailureCase

_ORDERS: str = '__ref("stg_orders")'
_TIMED_STAGING: str = FAILURE_BASE_STAGING.replace(
    "amount, status", "amount, status, CAST('2026-01-01' AS TIMESTAMP) AS ordered_at"
)

_SQLITE_CONFIG: str = (
    'name = "failure_corpus"\nadapter = "sqlite"\n\n[connection]\npath = "failure.sqlite"\n'
)
_POSTGRES_CONFIG: str = (
    'name = "failure_corpus"\nadapter = "postgres"\n\n'
    '[connection]\nhost = "localhost"\ndbname = "failure"\n\n[defaults]\nschema = "public"\n'
)
# Statements each dialect rejects, as a model body: (case name, code, project config, body).
_DIALECT_RULES: tuple[tuple[str, str, str, str], ...] = (
    (
        "sqlite-function-arity",
        "B240",
        _SQLITE_CONFIG,
        f"SELECT instr(status) AS found\nFROM {_ORDERS}\n",
    ),
    ("sqlite-star-without-from", "B241", _SQLITE_CONFIG, "SELECT *\n"),
    (
        "sqlite-in-sub-select-width",
        "B243",
        _SQLITE_CONFIG,
        f"SELECT order_id\nFROM {_ORDERS}\n"
        f"WHERE customer_id IN (SELECT order_id, customer_id FROM {_ORDERS})\n",
    ),
    (
        "sqlite-likelihood-probability",
        "B246",
        _SQLITE_CONFIG,
        f"SELECT order_id\nFROM {_ORDERS}\nWHERE likelihood(amount > 1, amount)\n",
    ),
    (
        "sqlite-scalar-window",
        "B247",
        _SQLITE_CONFIG,
        f"SELECT abs(amount) OVER () AS size\nFROM {_ORDERS}\n",
    ),
    (
        "sqlite-row-value-column",
        "B248",
        _SQLITE_CONFIG,
        f"SELECT (order_id, amount) AS pair\nFROM {_ORDERS}\n",
    ),
    (
        "postgres-row-sub-select-width",
        "B254",
        _POSTGRES_CONFIG,
        f"SELECT order_id\nFROM {_ORDERS}\n"
        f"WHERE (order_id, customer_id) = (SELECT order_id FROM {_ORDERS} LIMIT 1)\n",
    ),
    ("postgres-star-without-from", "B258", _POSTGRES_CONFIG, "SELECT *\n"),
    (
        "postgres-for-update-of-unknown",
        "B260",
        _POSTGRES_CONFIG,
        f"SELECT o.order_id\nFROM {_ORDERS} AS o\nFOR UPDATE OF missing\n",
    ),
    (
        "postgres-any-over-value",
        "B263",
        _POSTGRES_CONFIG,
        f"SELECT order_id\nFROM {_ORDERS}\nWHERE order_id = ANY (1)\n",
    ),
    (
        "postgres-named-argument-twice",
        "B264",
        _POSTGRES_CONFIG,
        f"SELECT make_interval(days => 1, days => 2) AS span\nFROM {_ORDERS}\n",
    ),
    (
        "postgres-unique-keys-number",
        "B265",
        _POSTGRES_CONFIG,
        f"SELECT JSON(1 WITH UNIQUE KEYS) AS doc\nFROM {_ORDERS}\n",
    ),
    (
        "postgres-format-json-number",
        "B266",
        _POSTGRES_CONFIG,
        f"SELECT JSON_ARRAY(1 FORMAT JSON) AS doc\nFROM {_ORDERS}\n",
    ),
    (
        "postgres-is-json-number",
        "B269",
        _POSTGRES_CONFIG,
        f"SELECT order_id\nFROM {_ORDERS}\nWHERE 1 IS JSON\n",
    ),
    (
        "postgres-collate-number",
        "B270",
        _POSTGRES_CONFIG,
        f'SELECT 1 COLLATE "C" AS one\nFROM {_ORDERS}\n',
    ),
    (
        "postgres-values-row-widths",
        "B275",
        _POSTGRES_CONFIG,
        "SELECT a, b\nFROM (VALUES (1, 2), (3)) AS v (a, b)\n",
    ),
    (
        "postgres-duplicate-window",
        "B276",
        _POSTGRES_CONFIG,
        f"SELECT SUM(amount) OVER w AS running\nFROM {_ORDERS}\n"
        "WINDOW w AS (ORDER BY order_id), w AS (ORDER BY customer_id)\n",
    ),
    (
        "postgres-json-table-duplicate-column",
        "B277",
        _POSTGRES_CONFIG,
        "SELECT a\nFROM JSON_TABLE('[]', '$' COLUMNS (a int PATH '$.a', a int PATH '$.b')) AS j\n",
    ),
    ("postgres-untyped-empty-array", "B278", _POSTGRES_CONFIG, "SELECT ARRAY[] AS items\n"),
    (
        "postgres-merge-action-outside-merge",
        "B279",
        _POSTGRES_CONFIG,
        "SELECT MERGE_ACTION() AS action\n",
    ),
    (
        "postgres-unnamed-xml-attribute",
        "B280",
        _POSTGRES_CONFIG,
        "SELECT XMLELEMENT(NAME order_row, XMLATTRIBUTES(1)) AS element\n",
    ),
    (
        "postgres-group-by-position",
        "B281",
        _POSTGRES_CONFIG,
        f"SELECT order_id\nFROM {_ORDERS}\nGROUP BY 2\n",
    ),
    ("postgres-bytea-trim", "B288", _POSTGRES_CONFIG, "SELECT btrim('abc'::bytea) AS trimmed\n"),
)

_INTERMEDIATE_PATH: str = "sql/models/intermediate/int_orders.sql"
_INTERMEDIATE: str = (
    'MODEL (\n  description "Doubled order amounts",\n);\n\n'
    "SELECT customer_id, amount * 2 AS doubled_amount\n"
    'FROM __ref("stg_orders")\n'
)

_FUNCTION_PATH: str = "sql/functions/sql/scaled_amount.sql"
_SCALED_AMOUNT: str = (
    "FUNCTION (\n"
    '  description "Scale an amount by an integer factor",\n'
    "  arguments (p_amount DOUBLE, p_factor INTEGER),\n"
    "  returns DOUBLE,\n);\n\n"
    "p_amount * p_factor\n"
)
_LOADED_SOURCE: str = (
    "  - name: raw_events\n    description: Loaded events.\n    managed: true\n"
    "    contract: enforced\n"
    "    columns:\n      - name: event_id\n        type: BIGINT\n"
    "      - name: load_seq\n        type: BIGINT\n"
)
_LOADER: str = (
    "from sqlbuild.loaders import loader\n\n\n"
    "@loader(write_strategy='append', cursor_column='loaded_at')\n"
    "def raw_events(ctx):\n    '''Load events.'''\n    return [{'event_id': 1, 'load_seq': 1}]\n"
)


def semantic_checks_failure_cases() -> tuple[FailureCase, ...]:
    """Return this lane's failure cases; the lane appends here without editing shared lists."""

    return (
        failure_case(
            name="semantic-recovered-downstream-uses",
            expected_code="B002",
            expected_message="Unknown column 'amonut' in raw_orders",
            expected_help="did you mean 'amount'?",
            expected_notes=(
                "raw_orders has: amount, status, customer_id, order_id",
                "1 downstream uses of stg_orders.amount were not checked because of this error",
            ),
            files={
                **staging_files(FAILURE_BASE_STAGING.replace("amount, status", "amonut, status")),
                **mart_body_files(
                    f"SELECT customer_id, SUM(amount) AS total_amount\nFROM {_ORDERS}\n"
                    "GROUP BY customer_id\n"
                ),
            },
        ),
        failure_case(
            name="semantic-recovered-uses-through-intermediate",
            expected_code="B002",
            expected_message="Unknown column 'amonut' in raw_orders",
            expected_help="did you mean 'amount'?",
            expected_notes=(
                "raw_orders has: amount, status, customer_id, order_id",
                "1 downstream uses of stg_orders.amount were not checked because of this error",
            ),
            files={
                **staging_files(FAILURE_BASE_STAGING.replace("amount, status", "amonut, status")),
                _INTERMEDIATE_PATH: _INTERMEDIATE,
                **mart_body_files(
                    "SELECT customer_id, SUM(doubled_amount) AS total_amount\n"
                    'FROM __ref("int_orders")\nGROUP BY customer_id\n'
                ),
            },
        ),
        failure_case(
            name="semantic-qualified-alias-unknown-column",
            expected_code="B002",
            expected_message="Unknown column 'amonut' in stg_orders (as o)",
            expected_help="did you mean 'amount'?",
            files=mart_body_files(
                f"SELECT o.customer_id, SUM(o.amonut) AS total_amount\nFROM {_ORDERS} AS o\n"
                "GROUP BY o.customer_id\n"
            ),
        ),
        failure_case(
            name="semantic-temporal-comparison-help",
            expected_code="B217",
            expected_help="compare with a timestamp, for example TIMESTAMP '2026-04-01'",
            expected_notes=("o.ordered_at is TIMESTAMP, 5 is INTEGER",),
            expected_location=(7, 7),
            files={
                **staging_files(_TIMED_STAGING),
                **mart_body_files(
                    f"SELECT o.customer_id, SUM(o.amount) AS total_amount\nFROM {_ORDERS} AS o\n"
                    "WHERE o.ordered_at > 5\nGROUP BY o.customer_id\n"
                ),
            },
        ),
        failure_case(
            name="semantic-type-error-unchecked-uses",
            expected_code="B212",
            expected_notes=(
                "1 downstream output uses were not type-checked because of this error",
                "status is TEXT, 1 is INTEGER",
            ),
            files={
                **staging_files(
                    FAILURE_BASE_STAGING.replace("amount, status", "status + 1 AS amount, status")
                ),
                **mart_body_files(
                    f"SELECT customer_id, SUM(amount) AS total_amount\nFROM {_ORDERS}\n"
                    "GROUP BY customer_id\n"
                ),
            },
        ),
        failure_case(
            name="semantic-rejected-opt-out-counts-findings",
            expected_code="P009",
            expected_message="`sql_analysis false` is not needed for model 'customer_totals'",
            expected_help="hiding: 2 unknown columns, 1 type mismatch (run `sqb compile`",
            files={
                **config_files("\n[settings]\nrequire_sql_analysis = true\n"),
                FAILURE_MART_PATH: (
                    'MODEL (\n  description "Order totals per customer",\n'
                    "  sql_analysis false,\n);\n\n"
                    "SELECT customer_id, SUM(refund) AS total_amount, MAX(amonut) AS top_amount\n"
                    f"FROM {_ORDERS}\nWHERE status > 5\nGROUP BY customer_id\n"
                ),
            },
        ),
        *_metadata_cases(),
        *_dialect_rule_cases(),
    )


def _metadata_cases() -> tuple[FailureCase, ...]:
    return (
        failure_case(
            name="semantic-udf-qualified-cast-argument-family",
            expected_code="B301",
            expected_message=(
                "Function 'scaled_amount' argument 'p_factor' expects INTEGER, received TEXT"
            ),
            files={
                _FUNCTION_PATH: _SCALED_AMOUNT,
                **mart_body_files(
                    "SELECT o.customer_id,\n"
                    '  __udf("scaled_amount")(o.amount, CAST(o.status AS VARCHAR))'
                    " AS total_amount\n"
                    f"FROM {_ORDERS} AS o\n"
                ),
            },
        ),
        failure_case(
            name="semantic-cursor-inputs-unknown-column",
            expected_code="B300",
            expected_message="cursor_inputs stg_orders references unknown column 'placed_at'",
            files={
                FAILURE_MART_PATH: (
                    'MODEL (\n  description "Order totals per customer",\n'
                    "  materialized incremental,\n  incremental_strategy delete_insert,\n"
                    "  unique_key [customer_id],\n  cursor customer_id,\n"
                    "  cursor_type integer,\n"
                    "  cursor_inputs (\n    stg_orders placed_at,\n  ),\n);\n\n"
                    "SELECT customer_id, SUM(amount) AS total_amount\n"
                    f"FROM {_ORDERS}\nGROUP BY customer_id\n"
                )
            },
        ),
        failure_case(
            name="semantic-source-cursor-unknown-column",
            expected_code="B300",
            expected_message="cursor_column references unknown column 'loaded_at'",
            expected_location=(4, 49),
            files={
                FAILURE_SOURCES_PATH: FAILURE_BASE_SOURCES + _LOADED_SOURCE,
                "python/nodes/loaders/raw_events/loader.py": _LOADER,
            },
        ),
    )


def _dialect_rule_cases() -> tuple[FailureCase, ...]:
    return (
        *(
            failure_case(
                name=f"semantic-dialect-{name}",
                expected_code=code,
                files={FAILURE_CONFIG_PATH: config, **mart_body_files(body)},
            )
            for name, code, config, body in _DIALECT_RULES
        ),
        failure_case(
            name="semantic-dialect-postgres-null-pseudo-type",
            expected_code="B218",
            expected_codes=("B218", "B282"),
            files={
                FAILURE_CONFIG_PATH: _POSTGRES_CONFIG,
                **mart_body_files("SELECT NULL::internal AS nothing\n"),
            },
        ),
    )
