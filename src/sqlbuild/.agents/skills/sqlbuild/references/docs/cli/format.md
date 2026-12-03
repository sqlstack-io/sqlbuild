<!-- generated-by: sqlbuild skills -->

# sqb format

> Apply canonical SQLBuild SQL formatting.

Online: https://sqlbuild.com/docs/cli/format/

Formats SQL files in parallel using SQLBuild's canonical, dialect-aware layout.

```bash
sqb format [flags]
```

| Flag | Description |
| --- | --- |
| `--check` | Fail if any file needs formatting without writing |
| `--diff` | Print proposed diffs without writing |
| `--fix` | Apply compiler-verified, meaning-preserving Rule fixes before formatting |
| `--no-cache` | Format every file instead of skipping unchanged clean files |
| `--allow-missing-secrets` | Run without provider secrets ([Secrets](../concepts/python-nodes/providers.md#secrets)) |
| `--select`, `-s`, `--select-file`, `--exclude` | Scope formatting to selected models |
| `--json` | Emit structured JSON output |

Clean unchanged files are cached and skipped on subsequent runs (`--fix` and `--no-cache` format
all files; SQL test files are always formatted).

## Line width and descriptions

Configure line width and description line limits in `sqlbuild_project.toml`:

```toml
[format]
line_width = 100
max_description_lines = 10
```

- `MODEL`, `SCENARIO`, `FUNCTION`, and `HOOK` headers require a non-empty `description`
  (`description-present` check) within `max_description_lines` wrapped at `line_width`
  (`description-length` check). See [Descriptions](../concepts/models/configuration.md#descriptions).
- Short descriptions format on one line (`"..."` or `"""..."""` if containing double quotes);
  longer or multi-paragraph descriptions wrap inside an indented `"""` block
  ([Folded descriptions](../concepts/models/configuration.md#folded-descriptions)).
- Single-item `SELECT` lists and single-condition `WHERE`/`QUALIFY`/`HAVING` stay inline when they
  fit; multi-item lists and `AND`/`OR` chains wrap one per line. String literals, comments, and
  type parameters are never broken.

## What formatting preserves

Formatting changes whitespace and the case of confirmed SQL keywords and built-in function calls
only—identifiers, aliases, JSON keys, UDF names, comments, casts, intrinsics, and CTE-producing
macro calls are preserved verbatim. If formatting cannot verify token and comment preservation
(including idempotence), the file is left unchanged and reported as `format-unsafe` (exiting
non-zero).

Formatting already-formatted SQL never changes model query fingerprints.

## Rule fixes (`--fix`)

`sqb format --fix` applies meaning-preserving Rule rewrites in memory, recompiling to verify that
no file gains diagnostics and no model changes output columns, types, nullability, dependencies, or
column lineage. Any file failing verification stays unchanged (`format-fix-verification-failed`).
Edits touching macro/intrinsic expansions or non-model SQL are skipped.

| Rule | `--fix` behavior |
| --- | --- |
| `SQLCLEAN002` implicit cartesian join | Rewrites comma join to `CROSS JOIN` (when unambiguous) |
| `SQLCLEAN003` conditionless join | Rewrites to `CROSS JOIN` on Snowflake only |
| `SQLCLEAN005` unused CTE | Removes unreferenced `SELECT` CTEs (without comments) |
| `SQLCLEAN006` redundant `DISTINCT` | Removes when projection coincides with `GROUP BY` |
| `SQLCLEAN008` bare `UNION` | Rewrites to `UNION DISTINCT` where supported |
| `SQLCLEAN017` constant row count | Rewrites `COUNT(1)` to `COUNT(*)` |
| `SQLCLEAN025` implicit inner join | Rewrites bare `JOIN ... ON` to `INNER JOIN` |
| `SQLCLEAN042` unused CTE output | Removes row-neutral unused columns from non-`DISTINCT`/non-positional CTEs |
| `description-quotes` | Rewrites `\"` / `""` escaped quotes in header descriptions to `"""..."""` |
| `SQLCLEAN001`, `013`, `023`, `030` | Refused (may alter semantics or portability) |

Use `--fix --check` or `--fix --diff` to preview fixes; `--json` reports each fix in `rule_fixes`.
