//! Codes, help texts and patterns Python's semantic completion uses.

pub(crate) const UNKNOWN_COLUMN_CODE: &str = "B002";
pub(crate) const COMPARISON_CODE: &str = "B217";
pub(crate) const AMBIGUOUS_COLUMN_CODE: &str = "B003";
pub(crate) const AMBIGUOUS_OUTPUT_PREFIX: &str = "Ambiguous output column ";
pub(crate) const AMBIGUOUS_OUTPUT_HELP: &str = "give each select item a distinct name, or refer to \
    the intended one by its expression, its position or, for a column, its input alias";
pub(crate) const SQL_TEST_COLUMN_CODE: &str = "B302";
pub(crate) const SCENARIO_FIXTURE_TYPE_CODE: &str = "B303";
pub(crate) const SEMANTIC_CODE_PREFIX: &str = "B";
pub(crate) const MODEL_RESOURCE_TYPE: &str = "model";
pub(crate) const GENERIC_DIALECT: &str = "generic";
pub(crate) const OPEN_PARENTHESIS: &str = "(";
pub(crate) const CLOSE_PARENTHESIS: &str = ")";
pub(crate) const PROJECTION_SEPARATOR: &str = ",";
pub(crate) const TYPE_CODES: [&str; 10] = [
    "B210", "B211", "B212", "B213", "B214", "B215", "B216", "B217", "B218", "B219",
];
pub(crate) const MIN_ABBREVIATION_LENGTH: usize = 3;
pub(crate) const MAX_EDIT_DISTANCE: usize = 2;
pub(crate) const DISPLAY_LIMIT: usize = 10;
pub(crate) const REQUIRE_SQL_ANALYSIS_KEY: &str = "require_sql_analysis";
pub(crate) const SETTING_SNIPPET_INDENT: &str = "            ";
pub(crate) const ADDITIONAL_HELP_SEPARATOR: &str = "\n  = help: ";
pub(crate) const TIMESTAMP_TYPE: &str = "TIMESTAMP";
pub(crate) const DATE_TYPE: &str = "DATE";
pub(crate) const BIGQUERY_DIALECT: &str = "bigquery";
pub(crate) const UNKNOWN_TYPE: &str = "UNKNOWN";
pub(crate) const UNKNOWN_COLUMN_REFERENCE_CODE: &str = "B300";
pub(crate) const TYPE_MISMATCH_CODE: &str = "B301";
pub(crate) const ARGUMENT_COUNT_CODE: &str = "B102";
pub(crate) const UDF_NAME_PREFIX: &str = "__sqlbuild_udf_";
pub(crate) const COLUMN_KIND: &str = "column";
pub(crate) const TIMESTAMP_KIND: &str = "timestamp";
pub(crate) const BOOLEAN_TYPE_NAME: &str = "BOOLEAN";
pub(crate) const CUSTOM_TYPE_NAME: &str = "CUSTOM";
pub(crate) const DECIMAL_TYPE_NAME: &str = "DECIMAL";
pub(crate) const TIMESTAMP_WITH_TIME_ZONE_TYPE_NAME: &str = "TIMESTAMPTZ";
pub(crate) const VARCHAR_DATA_TYPES: [&str; 2] = ["var_char", "varchar"];
pub(crate) const STRING_LITERAL_TYPE: &str = "VARCHAR";
pub(crate) const NUMBER_LITERAL_TYPE: &str = "DOUBLE";
pub(crate) const CURSOR_INPUTS_KEY: &str = "cursor_inputs";
pub(crate) const SQL_TEST_CTE_PATTERN: &str = r"\A__(?:expected|ref|source|seed)__(.+)\z";
/// An ISO date at the start of a text, capturing the time of day that may follow it.
pub(crate) const ISO_DATE_TIME_SHAPE_PATTERN: &str =
    r"\A\d{4}-\d{2}-\d{2}(?:[T ](\d{2}:\d{2}:\d{2}))?";
/// An ISO date at the start of a text that exists in the calendar, leap days included.
pub(crate) const CALENDAR_DATE_PATTERN: &str = r"\A(?:\d{4}-(?:(?:0[13578]|1[02])-(?:0[1-9]|[12]\d|3[01])|(?:0[469]|11)-(?:0[1-9]|[12]\d|30)|02-(?:0[1-9]|1\d|2[0-8]))|(?:\d{2}(?:0[48]|[2468][048]|[13579][26])|(?:[02468][048]|[13579][26])00)-02-29)";
/// A time of day that exists, with midnight also written as 24:00:00.
pub(crate) const CLOCK_TIME_PATTERN: &str = r"\A(?:(?:[01]\d|2[0-3]):[0-5]\d:[0-5]\d|24:00:00)\z";
pub(crate) const BOOLEAN_RESULT_KINDS: [&str; 18] = [
    "boolean",
    "and",
    "between",
    "eq",
    "exists",
    "gt",
    "gte",
    "ilike",
    "in",
    "is",
    "is_null",
    "like",
    "lt",
    "lte",
    "neq",
    "not",
    "or",
    "regexp_like",
];
/// Python's `_polyglot_type_name` table of serialised cast types.
pub(crate) const KNOWN_CAST_TYPE_NAMES: [(&str, &str); 13] = [
    ("big_int", "BIGINT"),
    ("bool", "BOOLEAN"),
    ("boolean", "BOOLEAN"),
    ("date", "DATE"),
    ("decimal", "DECIMAL"),
    ("double", "DOUBLE"),
    ("float", "FLOAT"),
    ("int", "INT"),
    ("integer", "INT"),
    ("text", "TEXT"),
    ("timestamp", "TIMESTAMP"),
    ("var_char", "TEXT"),
    ("varchar", "TEXT"),
];

/// Python's `_TYPE_WORDS` alternatives, tried in order between word boundaries.
pub(crate) const TYPE_WORDS: [&str; 18] = [
    "timestamp",
    "integer",
    "varchar",
    "boolean",
    "date",
    "interval",
    "double",
    "float",
    "decimal",
    "numeric",
    "bigint",
    "smallint",
    "text",
    "time",
    "string",
    "binary",
    "array",
    "struct",
];
pub(crate) const MISSING_PATTERN: &str = r"Unknown column '([^']+)'(?: in table '([^']+)')?";
pub(crate) const CONTEXT_SUFFIX_PATTERN: &str = r" \(context: [^)]*\)";
pub(crate) const QUOTED_PIECE_PATTERN: &str = r"'[^']*'";
/// One comparison operand, as a `compile_pattern` template.
pub(crate) const OPERAND_PATTERN: &str = r"(?:{TIMESTAMP}{S}+'[^']*'|{DATE}{S}+'[^']*'|'(?:[^']|'')*'|-?{D}+(?:\.{D}+)?|{L}{W}*(?:\.{L}{W}*)?)";
pub(crate) const QUALIFIER_PATTERN: &str = r#"(?:"((?:[^"]|"")+)"|([A-Za-z_]{W}*))\.\z"#;
pub(crate) const TEMPORAL_OPERAND_PATTERN: &str = r"\A({TIMESTAMP}|{DATE}){S}*'";
pub(crate) const INTEGER_OPERAND_PATTERN: &str = r"\A-?{D}+\z";
pub(crate) const DECIMAL_OPERAND_PATTERN: &str = r"\A-?{D}+\.{D}+\z";
pub(crate) const SQL_TEST_COLUMN_PATTERN: &str =
    r"'__(?:expected|ref)__(.+)' names unknown column '([^']+)'";

/// Python's `_SEMANTIC_HELP` catalogue.
pub(crate) const SEMANTIC_HELP: &[(&str, &str)] = &[
    ("B003", "qualify this column with the intended input alias"),
    (
        "B004",
        "give each referenced relation a visible alias in this scope",
    ),
    (
        "B005",
        "match the relation alias list to its available output columns",
    ),
    (
        "B101",
        "check the function spelling or declare the project function before using it",
    ),
    (
        "B102",
        "pass the number of arguments required by this function's signature",
    ),
    (
        "B103",
        "rewrite the truth-value test null-safely, for example COALESCE(x, FALSE) for x IS TRUE, \
         and NOT COALESCE(x, FALSE) or x IS DISTINCT FROM TRUE for x IS NOT TRUE",
    ),
    (
        "B104",
        "keep the ISO-8601 text without a cast, or convert it with datetime(), date() or \
         strftime()",
    ),
    (
        "B210",
        "use an expression whose inferred type satisfies this SQL construct",
    ),
    ("B211", "use a Boolean predicate in this condition"),
    (
        "B212",
        "use operands supported by this arithmetic operator, or convert them explicitly",
    ),
    (
        "B213",
        "supply argument types supported by this function or conditional expression",
    ),
    (
        "B214",
        "make the assigned expression compatible with the destination type",
    ),
    (
        "B215",
        "align the corresponding types in each set-operation branch",
    ),
    (
        "B216",
        "return the same number of columns on both sides of this operation",
    ),
    (
        "B217",
        "compare compatible types using a correctly typed literal or explicit conversion",
    ),
    (
        "B218",
        "choose a supported source-to-target cast for this dialect",
    ),
    (
        "B219",
        "declare or cast this expression's unknown type so it can be checked",
    ),
    (
        "B230",
        "add this expression to GROUP BY or use it inside an aggregate",
    ),
    (
        "B231",
        "move this aggregate to SELECT or HAVING, or compute it in an input CTE",
    ),
    (
        "B232",
        "use this window function with a valid OVER clause and window context",
    ),
    (
        "B233",
        "use distinct names for relations or CTEs within this scope",
    ),
    ("B234", "use a valid constant bound for LIMIT or OFFSET"),
    ("B240", "pass the number of arguments the function takes"),
    ("B241", "add a FROM clause, or list the values instead of *"),
    (
        "B242",
        "give each row as many values as the INSERT names columns",
    ),
    (
        "B243",
        "select as many columns as the comparison or expression reads",
    ),
    (
        "B244",
        "read the target's other rows through an alias of its own, or a sub-select",
    ),
    ("B245", "assign as many values as the column list names"),
    (
        "B246",
        "pass a constant probability, such as `likelihood(x, 0.5)`",
    ),
    (
        "B247",
        "remove the OVER clause, or call an aggregate or window function",
    ),
    ("B248", "select each value in its own column"),
    (
        "B250",
        "add LANGUAGE and the body's language, such as `LANGUAGE sql`",
    ),
    ("B251", "add RETURNS and the result type, or OUT parameters"),
    ("B252", "give each common table expression its own name"),
    ("B253", "add the body, with AS '...' or a SQL-standard body"),
    (
        "B254",
        "select as many columns in the sub-select as the row has values",
    ),
    ("B255", "give each parameter its own name"),
    (
        "B256",
        "order by a position from 1 to the number of result columns, or by an expression",
    ),
    (
        "B257",
        "qualify the column with a table or alias the FROM clause names",
    ),
    ("B258", "add a FROM clause, or name the values to select"),
    (
        "B259",
        "create the table as TEMPORARY, or drop the ON COMMIT clause",
    ),
    (
        "B260",
        "name in FOR UPDATE OF only tables or aliases the FROM clause reads",
    ),
    ("B261", "cast between two different types"),
    ("B262", "add RIGHTARG, and LEFTARG for a binary operator"),
    (
        "B263",
        "compare with an array, such as `ANY (ARRAY[1, 2])`, or with a sub-select",
    ),
    ("B264", "pass each named argument once"),
    ("B265", "pass the JSON as text, or drop WITH UNIQUE KEYS"),
    (
        "B266",
        "drop FORMAT JSON from a value that is no string, and JSON ENCODING from one that is no bytea",
    ),
    ("B268", "name at most as many columns as the query returns"),
    ("B269", "test a string, bytea, json or jsonb value"),
    ("B270", "apply COLLATE to a string value"),
    ("B271", "use an option the statement documents"),
    (
        "B272",
        "partition by a column, or by an expression that reads one",
    ),
    ("B273", "give each column its own name"),
    (
        "B275",
        "give every row of VALUES as many values as the first",
    ),
    ("B276", "give each window in the WINDOW clause its own name"),
    ("B277", "give each JSON_TABLE column and path its own name"),
    ("B278", "cast the empty array, such as `ARRAY[]::int[]`"),
    (
        "B279",
        "call MERGE_ACTION() only in a MERGE statement's RETURNING list",
    ),
    (
        "B280",
        "name each attribute with AS, and give each its own name",
    ),
    (
        "B281",
        "group by a position from 1 to the number of result columns, or by an expression",
    ),
    ("B282", "cast to a real type, such as `NULL::int`"),
    ("B283", "assign the columns from ROW(...) or a sub-select"),
    (
        "B284",
        "give the moving-aggregate and serialization options the options they need",
    ),
    (
        "B285",
        "drop MERGES or HASHES from an operator that does not return boolean",
    ),
    (
        "B286",
        "give the collation a provider PostgreSQL knows and the locale that provider needs",
    ),
    ("B287", "set the option to true, false, on, off, 1 or 0"),
    (
        "B288",
        "pass the bytes to trim as the second argument, or write TRIM(BOTH bytes FROM value)",
    ),
    (
        "B300",
        "change the metadata column name to an existing output column",
    ),
    (
        "B301",
        "align this declared metadata or audit value with the column or argument type",
    ),
    (
        "B302",
        "align the SQL-test fixture or expected columns with the tested resource's output",
    ),
];

/// Python's `_FINDING_KINDS`: a code test, then the singular and plural nouns.
pub(crate) const FINDING_KINDS: &[(&str, &str, &str)] = &[
    ("^B002$", "unknown column", "unknown columns"),
    ("^B003$", "ambiguous column", "ambiguous columns"),
    ("^B00[45]$", "reference error", "reference errors"),
    ("^B101$", "unknown function", "unknown functions"),
    ("^B102$", "function arity error", "function arity errors"),
    (
        "^B103$",
        "unsupported truth-value test",
        "unsupported truth-value tests",
    ),
    ("^B216$", "column count mismatch", "column count mismatches"),
    ("^B21\\d$", "type mismatch", "type mismatches"),
    (
        "^B23[0-2]$",
        "grouping or window error",
        "grouping or window errors",
    ),
    (
        "^B2[4-8]\\d$",
        "statement the dialect rejects",
        "statements the dialect rejects",
    ),
    ("^B3\\d\\d$", "metadata mismatch", "metadata mismatches"),
];
