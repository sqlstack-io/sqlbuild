"""The seed YAML audit example in the seeds documentation builds as documented."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.seed._test_types import (
    SeedAuditPromotionE2ETestCase,
    SeedYamlAuditE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_SEED_YAML: str = """\
seeds:
  - name: waffle_types
    description: Waffle types
    columns:
      - name: waffle_type_id
        type: INTEGER
        audits:
          - not_null
          - unique
      - name: price_cents
        type: INTEGER
    audits:
      - expression_is_true:
          expression: "price_cents >= 0"
          severity: error
"""
_PROMOTION_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/seed_audit_promotion"
_PROMOTION_FILES: tuple[str, ...] = (
    "sql/seeds/waffle_types.csv",
    "sql/seeds/waffle_types.yml",
    "sql/audits/generic/expression_is_true.sql",
)
_RELATION_AUDIT_SQL: str = "AUDIT ();\n\nSELECT *\nFROM @relation\nWHERE NOT (@expression)\n"


@pytest.mark.parametrize(
    "test_case",
    [
        SeedYamlAuditE2ETestCase(
            description="documented seed audits pass on valid rows",
            audit_sql=_RELATION_AUDIT_SQL,
            seed_csv="waffle_type_id,price_cents\n1,450\n2,525\n",
            expected_exit_code=0,
            expected_output_fragments=(
                "1/1  seed      waffle_types",
                "  audit     expression_is_true        PASS",
                "Checks  PASS=3  WARN=0  FAIL=0  INSUFFICIENT=0  TOTAL=3",
                "Completed successfully  PASS=1  WARN=0  FAIL=0  SKIP=0  TOTAL=1",
            ),
        ),
        SeedYamlAuditE2ETestCase(
            description="documented seed expression audit fails a negative price",
            audit_sql=_RELATION_AUDIT_SQL,
            seed_csv="waffle_type_id,price_cents\n1,450\n2,-1\n",
            expected_exit_code=1,
            expected_output_fragments=(
                "  audit     expression_is_true        FAIL  1 row",
                "waffle_types  (seed)",
                "\u2717 audit expression_is_true on waffle_types  1 row",
                "Checks  PASS=2  WARN=0  FAIL=1  INSUFFICIENT=0  TOTAL=3",
                "Completed with errors  PASS=0  WARN=0  FAIL=1  SKIP=0  TOTAL=1",
            ),
        ),
        SeedYamlAuditE2ETestCase(
            description="model-only audit on a seed points at @relation",
            audit_sql='AUDIT ();\n\nSELECT *\nFROM __ref("@model")\nWHERE NOT (@expression)\n',
            seed_csv="waffle_type_id,price_cents\n1,450\n",
            expected_exit_code=1,
            expected_output_fragments=(
                "sql/seeds/waffle_types.yml is missing argument 'model' for generic audit "
                "'expression_is_true'; a seed audit receives 'seed' and 'relation', not 'model', "
                "so read the attached relation with @relation",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_documented_seed_yaml_audits_when_building_then_audits_run_on_the_seed(
    test_case: SeedYamlAuditE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="waffle_seed_audits",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "waffle_seed_audits"\nadapter = "duckdb"\n'
                '[connection]\ndatabase = "waffles.duckdb"\n'
            ),
            "sql/seeds/waffle_types.csv": test_case.seed_csv,
            "sql/seeds/waffle_types.yml": _SEED_YAML,
            "sql/audits/generic/expression_is_true.sql": test_case.audit_sql,
        },
    )

    built: subprocess.CompletedProcess[str] = run_sqb(command=("build",), project_dir=project_dir)

    output: str = built.stdout + built.stderr
    assert built.returncode == test_case.expected_exit_code, (test_case.description, output)
    assert all(fragment in output for fragment in test_case.expected_output_fragments), (
        test_case.description,
        output,
    )


@pytest.mark.parametrize(
    "test_case",
    [
        SeedAuditPromotionE2ETestCase(
            description="an error-severity audit failure keeps the seed's previous rows",
            expression_severity="error",
            second_csv="waffle_type_id,price_cents\n1,450\n1,610\n",
            expected_exit_code=1,
            expected_rows=((1, 450), (2, 525)),
            expected_output_fragments=("target table not replaced",),
            expected_next_plan="waffle_types  (seed_changed)",
        ),
        SeedAuditPromotionE2ETestCase(
            description="passing audits replace the seed's rows",
            expression_severity="error",
            second_csv="waffle_type_id,price_cents\n1,450\n3,610\n",
            expected_exit_code=0,
            expected_rows=((1, 450), (3, 610)),
            expected_output_fragments=("Completed successfully",),
            expected_next_plan="waffle_types  (current)",
        ),
        SeedAuditPromotionE2ETestCase(
            description="a warn-severity audit failure still replaces the seed's rows",
            expression_severity="warn",
            second_csv="waffle_type_id,price_cents\n1,450\n3,-1\n",
            expected_exit_code=0,
            expected_rows=((1, 450), (3, -1)),
            expected_output_fragments=("expression_is_true        WARN",),
            expected_next_plan="waffle_types  (current)",
        ),
        SeedAuditPromotionE2ETestCase(
            description="immediate promotion replaces the rows before an error-severity audit fails",
            expression_severity="error",
            second_csv="waffle_type_id,price_cents\n1,450\n1,610\n",
            expected_exit_code=1,
            expected_rows=((1, 450), (1, 610)),
            expected_output_fragments=("target table already replaced",),
            expected_next_plan="waffle_types  (seed_changed)",
            settings_config='[settings]\ntable_promotion_mode = "immediate"\n',
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_changed_seed_when_its_audits_run_then_only_passing_rows_are_promoted(
    test_case: SeedAuditPromotionE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="waffle_seed_audits",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "waffle_seed_audits"\nadapter = "duckdb"\n'
                '[connection]\ndatabase = "waffles.duckdb"\n' + test_case.settings_config
            ),
            **{name: (_PROMOTION_FIXTURE / name).read_text() for name in _PROMOTION_FILES},
        },
    )
    seed_yaml: Path = project_dir / "sql/seeds/waffle_types.yml"
    seed_yaml.write_text(
        seed_yaml.read_text().replace(
            "severity: error", f"severity: {test_case.expression_severity}"
        )
    )
    first: subprocess.CompletedProcess[str] = run_sqb(command=("build",), project_dir=project_dir)
    assert first.returncode == 0, first.stdout + first.stderr
    (project_dir / "sql/seeds/waffle_types.csv").write_text(test_case.second_csv)

    second: subprocess.CompletedProcess[str] = run_sqb(command=("build",), project_dir=project_dir)

    output: str = second.stdout + second.stderr
    assert second.returncode == test_case.expected_exit_code, (test_case.description, output)
    assert all(fragment in output for fragment in test_case.expected_output_fragments), output
    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / "waffles.duckdb",
        sql="SELECT waffle_type_id, price_cents FROM waffle_types ORDER BY 1, 2",
    )
    assert tuple(rows) == test_case.expected_rows
    following: subprocess.CompletedProcess[str] = run_sqb(
        command=("build",), project_dir=project_dir
    )
    assert test_case.expected_next_plan in following.stdout + following.stderr, (
        following.stdout + following.stderr
    )
