<!-- generated-by: sqlbuild skills -->

# Configuration and selection

> Select built-in and custom Rules by exact code or family prefix.

Online: https://sqlbuild.com/docs/concepts/rules/configuration-and-selection/

## Contents

- Codes and families
- Rule options
- Focused selection
- SQL Rule thresholds and determinism

Configure built-in and custom Rules together:

```toml
[rules]
select = ["SQLCLEAN", "SQBRGRAPH", "XSQBRARCH"]
ignore = ["SQLCLEAN004"]
```

No configurable Rule runs until `select` names it: without `select`, and with `select = []`,
SQLBuild runs none. Mandatory compiler correctness always applies.

SQL Rules read the SQL that SQLBuild analyses, so they skip a model with `sql_analysis false`, an
audit or SQL test file whose headers all set `sql_analysis false`, and every model in a run with
`--no-sql-analysis`.

## Codes and families

SQL Rule codes use `SQLCLEAN<three digits>`, such as `SQLCLEAN004`. Other built-in codes use
`SQBR<FAMILY><three digits>`, such as `SQBRMODEL101` and `SQBRGRAPH101`. Custom codes use
`XSQBR<optional uppercase family><three digits>`, such as `XSQBRARCH001`.

A family is always the code with its final three digits removed:

```text
SQLCLEAN004   → SQLCLEAN
SQBRGRAPH101  → SQBRGRAPH
XSQBRARCH001  → XSQBRARCH
XSQBR001      → XSQBR
```

Exact codes select one Rule. Families select every matching Rule except the few that run only by
exact code, such as the [Performance Rules](performance-rules.md); `sqb rules show`
prints `Selected by its family: no` for those. `ignore` uses the same matching semantics and takes
precedence over `select`.

The Python Rules are the exception. `SQBR` does not select them: they run only when a selector names
`SQBRPYTHON` or one of its codes, as in `select = ["SQBR", "SQBRPYTHON"]`. `SQBRPYTHON` selects most
Python Rules, and the others need their exact code. `ignore = ["SQBR"]`
still turns them off. See [Python Rules](python-rules.md#selecting-the-python-rules).

A selector that matches no Rule fails with `C000`.

Use the catalogue to inspect available codes and metadata:

```bash
sqb rules list
sqb rules show SQLCLEAN004
```

## Rule options

Built-in and Custom Rules can declare typed options. Configure them by exact code:

```toml
[rules.rule_options.XSQBRNAME001]
required_prefix = "order"

[rules.rule_options.SQBRTEST203]
allowed_tests = ["customers__reviewed_empty_input"]
```

`SQBRTEST203` (`empty-input-only-test`) accepts `allowed_tests`, a list of SQL test names that are
reviewed exceptions. Listed tests are not flagged and still count toward `SQBRTEST202`'s
`min_tests_per_model`. Entries that name no existing test are reported as stale. See
[Empty-input tests](../testing-reference.md#empty-input-tests).

`SQBRGRAPH103` and `SQBRPROJECT107` accept `published_layers`, and `SQBRPROJECT107` accepts
`allowed_qualifiers`, a list of `{ qualifier, reason }` or `{ paths, reason }` tables with an
optional `domain`; `qualifier` and `paths` accept globs. See
[Published-layer Rules](published-layer-rules.md).

The Python Rules take whole-number limits such as `max_arguments` for `SQBRPYTHON504`; see
[Python Rules](python-rules.md#rule-options).

`SQBRORCHESTRATION101` accepts `max_named_selectors`, the most nodes one job or sensor selection may
name one by one (default 3); see [Orchestration Rules](orchestration-rules.md).

Unknown Rule codes, option names, and invalid option values fail configuration.

## Focused selection

Run one exact Rule or family while developing or adopting it:

```bash
sqb rules run SQLCLEAN004
sqb rules run SQLCLEAN
sqb rules run XSQBRARCH --select customer_orders
```

Focused execution constructs the compiler facts needed by the selected Rules. It does not replace
the complete configured enforcement performed by `sqb compile`.

  See every `sqb rules` command and exit code.

## SQL Rule thresholds and determinism

Configure project-wide SQL Rule thresholds in `sqlbuild_project.toml`:

```toml
[rules.thresholds]
max_literal_length = 100   # SQLCLEAN044 (default)
max_ranking_order_by = 5   # SQLCLEAN043 (default)
```

| Rule | What it checks |
| --- | --- |
| `SQLCLEAN018` | Every `ROW_NUMBER`, `FIRST_VALUE`, and `LAST_VALUE` window must be provably deterministic (`PARTITION BY` + `ORDER BY` covers a unique key from `unique`+non-null audits, `merge` `unique_key`, or keyless-cursor `delete_insert` `unique_key`) |
| `SQLCLEAN040` | `JOIN ... ON` predicates must compare plain columns or literals rather than computed expressions |
| `SQLCLEAN041` | The last top-level CTE must be named `final` (pair with `SQLCLEAN035`) |
| `SQLCLEAN042` | Every output column of a non-final CTE must be read later (`sqb format --fix` removes safe unused columns) |
| `SQLCLEAN043` | Ranking windows (`ROW_NUMBER`, `RANK`, `DENSE_RANK`, `FIRST_VALUE`, `LAST_VALUE`) sort by at most `max_ranking_order_by` expressions |
| `SQLCLEAN044` | String literals longer than `max_literal_length` must be moved to a scoped `@const` |
| `SQLCLEAN045` | A JSON parse function (`PARSE_JSON`, `TRY_PARSE_JSON`, `SAFE.PARSE_JSON`, DuckDB `JSON`) applied more than once to the same column in one `SELECT` |

Findings that `sqb format --fix` can fix are marked fixable in text output and `"fixable": true` in
`sqb rules --json run`. See `sqb rules show <code>` or the
[SQLClean Rule reference](https://sqlclean.io/docs/rules/overview/) for full details on each SQL Rule.

Family selectors such as `select = ["SQLCLEAN", "SQBRMODEL", "SQBRGRAPH"]` pick up new built-in
Rules when you upgrade SQLBuild.
