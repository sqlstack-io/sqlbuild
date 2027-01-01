<!-- generated-by: sqlbuild skills -->

# Configuration folder

> Split connections, targets, defaults and rules out of sqlbuild_project.toml.

Online: https://sqlbuild.com/docs/concepts/project-config-folder/

Set `config_dir` in `sqlbuild_project.toml` and move connections, targets, defaults or rules into
that folder, each as one file or a folder of files. SQLBuild joins them with the project file, so
compiles, plans and runs give the same result as one file.

```text
<project>/
├── config/
│   ├── connections.toml
│   ├── targets/
│   │   ├── dev.toml
│   │   └── prod.toml
│   ├── defaults.toml
│   └── rules/
│       ├── main.toml
│       └── exceptions.toml
├── sql/
└── sqlbuild_project.toml
```

```toml
# sqlbuild_project.toml
name = "waffle_shop"
adapter = "duckdb"
default_target = "dev"
config_dir = "config"
```

```toml
# config/targets/prod.toml
[targets.prod]
connection = "warehouse"
schema = "prod"
```

## Categories

Each category is either `<category>.toml` or a `<category>/` folder of `.toml` files, which may
have subfolders. A category file holds only its own sections:

| Category | Sections |
| --- | --- |
| `connections` | `[connections]` |
| `targets` | `[targets]` |
| `defaults` | `[defaults]`, `[path_defaults]`, `[materialization_defaults]` |
| `rules` | `[rules]` |

Every other section, such as `[settings]`, `[vars]` or `[git]`, stays in `sqlbuild_project.toml`.

## One place for each setting

- A category lives in the folder or in `sqlbuild_project.toml`, not both.
- Within a category folder, each setting lives in one file. Splitting targets across files works:
  `targets/dev.toml` sets `[targets.dev]` and `targets/prod.toml` sets `[targets.prod]`.
- The `[rules]` lists `rule_ignores`, `rule_exceptions` and `graph_edge_exceptions` are the
  exception: every rules file can add entries, and SQLBuild joins them in path order. Each file
  writes them as a list of tables or an inline list.

```toml
# config/rules/exceptions.toml
[[rules.rule_exceptions]]
rule = "SQBRMODEL102"
path = "sql/models/orders.sql"
reason = "Orders keeps its legacy name until the reporting cutover."
```

## Errors

Every refusal names the file and line to fix:

| Message | Fix |
| --- | --- |
| `config/targets/b.toml:2 sets targets.dev, which config/targets/a.toml:1 already sets; each setting lives in one file` | Keep the target in one of the two files |
| `sqlbuild_project.toml:12 sets [targets], and config/targets/ holds targets too; set targets in one place` | Move the section into the folder, or remove the folder's category |
| `config/targets.toml:4 holds [defaults], which a targets file cannot hold; move it to config/defaults.toml or config/defaults/` | Move the section to its category |
| `config/notes.toml is not a configuration category; …` | Rename it to a category or move its sections back to `sqlbuild_project.toml` |
| `config/targets.toml and config/targets both hold targets; keep targets in one of them` | Keep the file or the folder |
| `sqlbuild_project.toml sets config_dir = "config", but config is not a folder in the project; …` | Create the folder or remove `config_dir` |
| `config/rules/b.toml:2 sets rules.rule_ignores to a value that is not a list, and config/rules/a.toml:1 lists it; …` | Write the entries as a list in every file |
| `config/targets/again links to another folder; …` | Replace the link with the folder's files |

A setting that fails validation is reported at the file and line of the key it rejects: the folder
file that wrote it, or `sqlbuild_project.toml` for the settings that stay there. For example,
`config/targets/dev.toml:4 targets.dev contains unknown key(s): shcema`,
`sqlbuild_project.toml:13 git.base_ref must be a non-empty git ref such as 'origin/main'` or
`config/rules/exceptions.toml:1: rules.rule_exceptions.reason must be a non-empty value`.

## Details

- `config_dir` is a relative path inside the project folder, and a link can't take it outside.
  SQLBuild allows the folder at the project's top level without listing it in `extra_paths`.
- Every command reads the joined configuration, including Recall's connections and the
  snapshot `sqb location publish` sends.
- `sqb mv` and `sqb rename` don't rewrite settings that name a model, in the folder or in
  `sqlbuild_project.toml`; update those by hand.
- `sqlbuild_local.toml` overrides apply on top of the joined configuration, as for a single file.
- Rule findings about a stale setting, such as an unused `graph_edge_exceptions` entry, point to
  the folder file and line that wrote it.
- Moving settings into the folder changes no definition, so `--since` selects nothing for it.
- Files and folders whose names start with `.` are ignored.
