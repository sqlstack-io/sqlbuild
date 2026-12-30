<!-- generated-by: sqlbuild skills -->

# Execution and caching

> Understand Rule enforcement order, focused runs, and dependency-aware reuse.

Online: https://sqlbuild.com/docs/concepts/rules/execution-and-caching/

Run `sqb compile` to check the whole project. SQLBuild evaluates the selected Rules in this order:

1. discovery, expansion, and mandatory compiler correctness
2. selected native built-in Rules
3. selected custom Python Rules
4. artifact completion

Native built-ins always run before custom Rules. Structured compile output reports built-in and
custom durations separately, together with cache hits and misses.

## What a selection checks

`sqb rules run` is intentionally focused. Use it to inspect one exact code or family, but run the
normal compiler before treating the complete project as valid.

With a selection (`sqb rules run --select`, `sqb plan`, `sqb build`), built-in and custom Rules still
evaluate the whole project with every exception, as `sqb compile` does, so a Rule that reads the graph
sees every dependency and dependent. The selection only filters the report to findings on selected
models and on files that are not models, so a selection never reports a finding that `sqb compile`
would not, and it reuses the cache `sqb compile` writes. SQL lint Rules check each selected file on its
own.

## Dependency-aware caching

SQLBuild rechecks a Rule when a fact it reads changes. It saves results per model for model Rules,
per file for Python Rules, and once for project Rules. `SQBRPYTHON305` and `SQBRPYTHON306` inspect
the whole Python tree, so any Python edit rechecks them.

After a SQL edit, a custom Rule can read the following facts without forcing SQLBuild to recompile
unchanged models:

- Model names, paths, and materializations, including models under a folder
- Dependencies and dependents, including their names, paths, and materializations
- Authored and expanded SQL and the source position of the query
- Public enums and constants

For example, a project Rule can check every model's expanded SQL after you edit one model.
If it also needs an unchanged model's inferred columns, SQLBuild can run a full compile instead.
The `Full compile:` message identifies the Rule and the missing fact, such as `columns.inferred`.

Pass `--no-cache` to `sqb compile`, `sqb plan`, or `sqb build` to evaluate every built-in and
custom Rule fresh without reading or writing cached results.

## Agent guidance

Generate project-specific guidance from the configured Rules:

```bash
sqb rules skills
sqb rules skills --check
```

SQLBuild manages `.agents/skills/sqlbuild-rules/SKILL.md`,
`.claude/skills/sqlbuild-rules/SKILL.md`, and `.opencode/skills/sqlbuild-rules/SKILL.md` without
overwriting divergent or unowned content.
