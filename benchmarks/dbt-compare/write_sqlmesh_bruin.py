"""Derive SQLMesh and Bruin projects from the dbt project that write_dbt_dense.py wrote.

Usage: python write_sqlmesh_bruin.py PROJECT_ROOT

Reads PROJECT_ROOT/dbt and writes PROJECT_ROOT/sqlmesh and PROJECT_ROOT/bruin-split, with the same
models, folders, SQL bodies, column types, not_null checks, seeds and DAG. Both read the sources
from PROJECT_ROOT/warehouse.duckdb, like the dbt project.

- `ref()` and `source()` become table names: `analytics.<model>` and `raw.<table>`.
- dbt's Jinja macros become SQLMesh Python macros (`@macro_...`) and stay Jinja macros in Bruin.
- Neither tool has project UDFs, so each `function()` call is inlined as the function's body.
- Unit tests are left out: `sqlmesh plan --skip-tests` and `bruin validate` don't run them, as
  `dbt compile` doesn't.
"""

import argparse
import re
import shutil
import subprocess
from pathlib import Path

import yaml

REF_RE = re.compile(r"\{\{ ref\('([^']+)'\) \}\}")
SOURCE_RE = re.compile(r"\{\{ source\('([^']+)', '([^']+)'\) \}\}")
MACRO_CALL_RE = re.compile(r'\{\{ (macro_\d{3}_\d{5})\("([^"]*)"\) \}\}')
FUNCTION_RE = re.compile(r"\{\{ function\('([^']+)'\) \}\}\(")
BASE_DEF_RE = re.compile(
    r"\{% macro (\w+)\(expression\) -%\}\(\{\{ expression \}\} \+ (\d+)\)\{%- endmacro %\}"
)
CHAINED_DEF_RE = re.compile(
    r"\{% macro (\w+)\(expression\) -%\}"
    r"\{\{ (\w+)\('\(' ~ expression ~ ' \+ (\d+)\)'\) \}\}\{%- endmacro %\}"
)


def inline_functions(sql: str, bodies: dict[str, str]) -> str:
    """Replace each `{{ function('f') }}(arg)` with the function's body applied to arg."""
    while match := FUNCTION_RE.search(sql):
        depth, end = 1, match.end()
        while depth:
            depth += {"(": 1, ")": -1}.get(sql[end], 0)
            end += 1
        arg = sql[match.end() : end - 1]
        body = bodies[match.group(1)].replace("input_value", f"({arg})")
        sql = sql[: match.start()] + f"({body})" + sql[end:]
    return sql


def load_dbt(dbt: Path):
    models: dict[str, dict] = {}
    for yml in dbt.glob("models/**/_models.yml"):
        for model in yaml.safe_load(yml.read_text())["models"]:
            model["dir"] = yml.parent.relative_to(dbt / "models")
            models[model["name"]] = model
    sources = yaml.safe_load((dbt / "models" / "_sources.yml").read_text())["sources"][0]["tables"]
    seeds = yaml.safe_load((dbt / "seeds" / "_seeds.yml").read_text())["seeds"]
    functions = yaml.safe_load((dbt / "functions" / "_functions.yml").read_text())["functions"]
    bodies = {
        f["name"]: (dbt / "functions" / f"{f['name']}.sql").read_text().strip() for f in functions
    }
    macros: list[tuple[str, str, int]] = []  # name, base macro or "", offset
    for path in sorted(dbt.glob("macros/**/*.sql")):
        text = path.read_text()
        for m in BASE_DEF_RE.finditer(text):
            macros.append((m.group(1), "", int(m.group(2))))
        for m in CHAINED_DEF_RE.finditer(text):
            macros.append((m.group(1), m.group(2), int(m.group(3))))
    return models, sources, seeds, bodies, macros


def table_sql(
    dbt: Path, model: dict, bodies: dict[str, str], seed_names: set[str]
) -> tuple[str, list[str]]:
    sql = (dbt / "models" / model["dir"] / f"{model['name']}.sql").read_text()
    refs = REF_RE.findall(sql)
    sql = REF_RE.sub(
        lambda m: f"{'raw' if m.group(1) in seed_names else 'analytics'}.{m.group(1)}", sql
    )
    sql = SOURCE_RE.sub(lambda m: f"raw.{m.group(2)}", sql)
    return inline_functions(sql, bodies), refs


def write_sqlmesh(root: Path, dbt: Path, models, sources, seeds, bodies, macros) -> None:
    out = root / "sqlmesh"
    shutil.rmtree(out, ignore_errors=True)
    (out / "models").mkdir(parents=True)
    (out / "macros").mkdir()
    (out / "seeds").mkdir()
    (out / "config.yaml").write_text(
        "gateways:\n  local:\n    connection:\n      type: duckdb\n"
        f"      database: {(root / 'warehouse.duckdb').resolve()}\n"
        "    state_connection:\n      type: duckdb\n      database: state.duckdb\n"
        "default_gateway: local\nmodel_defaults:\n  dialect: duckdb\n"
    )
    external = [
        {
            "name": f"warehouse.raw.{s['name']}",
            "columns": {c["name"]: c["data_type"] for c in s["columns"]},
        }
        for s in sources
    ]
    (out / "external_models.yaml").write_text(yaml.safe_dump(external, sort_keys=False))
    lines = ["from sqlmesh import macro", ""]
    offsets = {name: (base, offset) for name, base, offset in macros}
    for name, base, offset in macros:
        if base:
            body = f"f\"(({{expression.sql(dialect='duckdb')}} + {offset}) + {offsets[base][1]})\""
        else:
            body = f"f\"({{expression.sql(dialect='duckdb')}} + {offset})\""
        lines += ["", "@macro()", f"def {name}(evaluator, expression):", f"    return {body}", ""]
    (out / "macros" / "dense.py").write_text("\n".join(lines))
    seed_names = {s["name"] for s in seeds}
    for seed in seeds:
        shutil.copy(dbt / "seeds" / f"{seed['name']}.csv", out / "seeds")
        cols = ", ".join(f"{k} {v.upper()}" for k, v in seed["config"]["column_types"].items())
        (out / "models" / f"{seed['name']}.sql").write_text(
            f"MODEL (\n  name raw.{seed['name']},\n"
            f"  kind SEED (path '../seeds/{seed['name']}.csv'),\n"
            f"  columns ({cols})\n);\n"
        )
    for model in models.values():
        sql, _refs = table_sql(dbt, model, bodies, seed_names)
        sql = MACRO_CALL_RE.sub(lambda m: f"@{m.group(1)}({m.group(2)})", sql)
        cols = ", ".join(f"{c['name']} {c['data_type'].upper()}" for c in model["columns"])
        not_null = [c["name"] for c in model["columns"] if "not_null" in c.get("data_tests", [])]
        audits = f",\n  audits (not_null(columns := ({', '.join(not_null)})))" if not_null else ""
        kind = "VIEW" if model["config"]["materialized"] == "view" else "FULL"
        path = out / "models" / model["dir"] / f"{model['name']}.sql"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(
            f"MODEL (\n  name analytics.{model['name']},\n  kind {kind},\n"
            f"  columns ({cols}){audits}\n);\n\n{sql}"
        )


def write_bruin(
    root: Path, dbt: Path, models, sources, seeds, bodies, out_name: str, size: int
) -> None:
    """Write a Bruin repository with pipelines of at most `size` assets each.

    Bruin dependencies only work within a pipeline (cross-pipeline ones need Bruin Cloud), so a
    `ref()` to a model in another pipeline stays a table name in the SQL without a `depends` entry.
    """
    out = root / out_name
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir()
    # Bruin finds .bruin.yml at the root of a Git repository.
    subprocess.run(["git", "init", "-q", str(out)], check=True)
    (out / ".bruin.yml").write_text(
        "default_environment: default\nenvironments:\n  default:\n    connections:\n      duckdb:\n"
        f"        - name: duckdb-default\n          path: {(root / 'warehouse.duckdb').resolve()}\n"
    )
    names = sorted(models)
    pipeline_of = {name: i // size for i, name in enumerate(names)}
    for p in sorted(set(pipeline_of.values())):
        pipeline = out / f"dense_{p:03d}"
        (pipeline / "assets").mkdir(parents=True)
        (pipeline / "macros").mkdir()
        (pipeline / "pipeline.yml").write_text(
            f"name: dense_{p:03d}\ndefault_connections:\n  duckdb: duckdb-default\n"
        )
        for i, path in enumerate(sorted(dbt.glob("macros/**/*.sql"))):
            shutil.copy(path, pipeline / "macros" / f"m{i:05d}.sql")
    first = out / "dense_000"
    seed_names = {s["name"] for s in seeds}
    for seed in seeds:
        shutil.copy(dbt / "seeds" / f"{seed['name']}.csv", first / "assets")
        cols = [{"name": k, "type": v} for k, v in seed["config"]["column_types"].items()]
        asset = {
            "name": f"raw.{seed['name']}",
            "type": "duckdb.seed",
            "parameters": {"path": f"{seed['name']}.csv"},
            "columns": cols,
        }
        (first / "assets" / f"{seed['name']}.asset.yml").write_text(
            yaml.safe_dump(asset, sort_keys=False)
        )
    for model in models.values():
        sql, refs = table_sql(dbt, model, bodies, seed_names)
        p = pipeline_of[model["name"]]
        same = [
            r
            for r in dict.fromkeys(refs)
            if (r in seed_names and p == 0) or pipeline_of.get(r) == p
        ]
        header = {
            "name": f"analytics.{model['name']}",
            "type": "duckdb.sql",
            "materialization": {"type": model["config"]["materialized"]},
            "depends": [f"{'raw' if r in seed_names else 'analytics'}.{r}" for r in same],
            "columns": [
                {"name": c["name"], "type": c["data_type"]}
                | (
                    {"checks": [{"name": "not_null"}]}
                    if "not_null" in c.get("data_tests", [])
                    else {}
                )
                for c in model["columns"]
            ],
        }
        if not header["depends"]:
            del header["depends"]
        path = out / f"dense_{p:03d}" / "assets" / model["dir"] / f"{model['name']}.sql"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(f"/* @bruin\n{yaml.safe_dump(header, sort_keys=False)}@bruin */\n\n{sql}")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("root", type=Path)
    args = parser.parse_args()
    dbt = args.root / "dbt"
    models, sources, seeds, bodies, macros = load_dbt(dbt)
    write_sqlmesh(args.root, dbt, models, sources, seeds, bodies, macros)
    # The benchmark measures Bruin with pipelines of at most 500 models.
    write_bruin(args.root, dbt, models, sources, seeds, bodies, "bruin-split", 500)


if __name__ == "__main__":
    main()
