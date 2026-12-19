"""Exercise the same build lifecycle on local and server warehouses."""

from __future__ import annotations

import json
import subprocess
from collections.abc import Callable, Sequence
from pathlib import Path
from textwrap import dedent

from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb


def check_run_hooks(
    *,
    tmp_path: Path,
    config: str,
    schema: str,
    query: Callable[[str], Sequence[tuple[object, ...]]],
) -> list[tuple[object, ...]]:
    table = f"{schema}.hook_log"
    hooks = f"""
[vars]
region = "west"
[hooks]
pre_run = [
  'inline_sql("CREATE TABLE IF NOT EXISTS {table} (step INTEGER, failed BOOLEAN)")',
  'python("record", step: 1)',
]
post_run = ['inline_sql("SELECT 1 FROM missing_relation")']
[targets.dev.hooks]
post_run = ['sql("finish", step: 2)', 'python("record", step: 3)']
"""
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="run_hooks",
        repo_files={
            "sqlbuild_project.toml": config + hooks,
            "sql/hooks/python/record.py": dedent(f'''
                from sqlbuild.hooks import hook


                @hook
                def record(ctx, step):
                    """Record the outcome at this point in the build."""
                    settings = (ctx.target, ctx.vars["region"], ctx.target_config.name)
                    if settings != ("dev", "west", "dev"):
                        raise ValueError("Missing effective project settings")
                    if step == 0:
                        return ctx.skip(reason="no orders")
                    ctx.execute_sql(f"INSERT INTO {table} VALUES ({{step}}, {{ctx.run_failed}})")
            '''),
            "sql/hooks/sql/finish.sql": (
                'HOOK (description "Record the SQL outcome.");\n'
                f"INSERT INTO {table} SELECT @step, __run_failed() WHERE EXISTS "
                f"(SELECT 1 FROM {table} WHERE step = 1)\n"
            ),
            "sql/models/orders.sql": (
                'MODEL (description "Orders", materialized table);\nSELECT 1 AS id\n'
            ),
            "sql/models/invalid_order.sql": (
                'MODEL (description "Invalid order", materialized table);\n'
                "SELECT CAST('invalid' AS INTEGER) AS id\n"
            ),
        },
    )
    plan: subprocess.CompletedProcess[str] = run_sqb(
        command=("plan", "--json"), project_dir=project
    )
    assert plan.returncode == 0, plan.stderr
    assert json.loads(plan.stdout)["run_hooks"] == [
        "pre_run[0] inline_sql",
        "pre_run[1] python(record)",
        "post_run[0] sql(finish)",
        "post_run[1] python(record)",
    ]
    assert not query(
        "SELECT 1 FROM information_schema.tables "
        f"WHERE table_schema='{schema}' AND table_name='hook_log'"
    )
    partial: subprocess.CompletedProcess[str] = run_sqb(
        command=("build", "--select", "orders"), project_dir=project
    )
    assert partial.returncode == 0, partial.stdout + partial.stderr
    rows = f"SELECT step, failed FROM {table} ORDER BY step, failed"
    assert list(query(rows)) == [(1, False), (2, False), (3, False)]
    failed: subprocess.CompletedProcess[str] = run_sqb(command=("build",), project_dir=project)
    assert failed.returncode != 0
    assert "invalid_order" in failed.stdout + failed.stderr
    outcomes: list[tuple[object, ...]] = list(query(rows))
    empty: subprocess.CompletedProcess[str] = run_sqb(
        command=("build", "--exclude", "*"), project_dir=project
    )
    assert empty.returncode == 0, empty.stdout + empty.stderr
    assert list(query(rows)) == sorted([*outcomes, (1, False), (2, False), (3, False)])
    path: Path = project / "sqlbuild_project.toml"
    (project / "sql/models/customers.sql").write_text(
        'MODEL (description "Customers", materialized table);\nSELECT 1 AS id\n'
    )
    path.write_text(config + hooks.replace("step: 1", "step: 0"))
    stopped: subprocess.CompletedProcess[str] = run_sqb(
        command=("build", "--select", "customers"), project_dir=project
    )
    assert stopped.returncode != 0
    assert "Run hooks can't skip" in stopped.stdout + stopped.stderr
    assert not query(
        "SELECT 1 FROM information_schema.tables "
        f"WHERE table_schema='{schema}' AND table_name='customers'"
    )
    path.write_text(
        config
        + hooks.replace("step: 3)'", "step: 3)', 'inline_sql(\"SELECT * FROM missing_relation\")'")
    )
    post: subprocess.CompletedProcess[str] = run_sqb(
        command=("build", "--select", "orders"), project_dir=project
    )
    assert post.returncode != 0
    assert "post_run failed" in post.stdout + post.stderr
    path.write_text(config + hooks)
    (project / "sql/models/invalid_order.sql").unlink()
    check: Path = project / "python/nodes/orders/checks.py"
    check.parent.mkdir(parents=True, exist_ok=True)
    check.write_text(
        "from sqlbuild.checks import check\nfrom sqlbuild.refs import model\n\n\n"
        '@check(depends_on=model("orders"))\n'
        "def check_orders(ctx):\n"
        '    """Reject orders after the SQL nodes succeed."""\n'
        '    return ctx.fail(message="Orders rejected")\n'
    )
    before: list[tuple[object, ...]] = list(query(rows))
    rejected: subprocess.CompletedProcess[str] = run_sqb(command=("build",), project_dir=project)
    assert rejected.returncode != 0, rejected.stdout + rejected.stderr
    assert "Orders rejected" in rejected.stdout + rejected.stderr, rejected.stdout + rejected.stderr
    assert list(query(rows)) == sorted([*before, (1, False), (2, True), (3, True)])
    return outcomes
