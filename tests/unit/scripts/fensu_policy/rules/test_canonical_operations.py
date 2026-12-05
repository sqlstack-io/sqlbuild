from textwrap import dedent

import pytest
from fensu import RuleCase, RuleResult, evaluate_rule

from scripts.fensu_policy.rules.canonical_operations import (
    dbt_graph_projection,
    dbt_reference_resolution,
    node_failure_record,
    selector_marker_parsing,
    single_macro_load_site,
    source_freshness_batch_write,
    source_freshness_sql_ownership,
)
from tests.unit.scripts.fensu_policy.rules._test_types import CustomRuleTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        CustomRuleTestCase(
            description="ad hoc dbt reference comparison faults",
            path="src/sqlbuild/integrations/dbt/_helpers/planning/ref_scan.py",
            source="is_dbt = reference.ref_kind == SqlReferenceKind.DBT_REF\n",
            expected_fault_count=1,
        ),
        CustomRuleTestCase(
            description="qualified dbt reference comparison faults",
            path="src/sqlbuild/integrations/dbt/_helpers/planning/ref_scan.py",
            source=("is_dbt = reference.ref_kind == references.SqlReferenceKind.DBT_REF\n"),
            expected_fault_count=1,
        ),
        CustomRuleTestCase(
            description="central dbt reference comparison passes",
            path="src/sqlbuild/integrations/dbt/_helpers/manifest/sqlbuild_refs.py",
            source="is_dbt = reference.ref_kind == SqlReferenceKind.DBT_REF\n",
            expected_fault_count=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_dbt_code_when_checking_reference_resolution_then_matches_contract(
    test_case: CustomRuleTestCase,
) -> None:
    result: RuleResult = evaluate_rule(
        rule=dbt_reference_resolution,
        test_case=RuleCase(
            description=test_case.description,
            source=test_case.source,
            expected_fault_count=test_case.expected_fault_count,
            path=test_case.path,
            scope=test_case.scope,
            scope_root=test_case.scope_root,
            files=test_case.files,
        ),
    )

    assert result.fault_count == test_case.expected_fault_count


@pytest.mark.parametrize(
    "test_case",
    [
        CustomRuleTestCase(
            description="ad hoc graph key construction faults",
            path="src/sqlbuild/integrations/dbt/_helpers/planning/projection.py",
            source="key = GraphNodeKey(node_type='dbt', node_name='model')\n",
            expected_fault_count=1,
        ),
        CustomRuleTestCase(
            description="qualified graph key construction faults per call",
            path="src/sqlbuild/integrations/dbt/_helpers/planning/projection.py",
            source=(
                "graph = models.GraphNodeKey(node_type='dbt', node_name='model')\n"
                "stale = models.SelectionStalenessNodeKey(node_type='dbt', node_name='model')\n"
            ),
            expected_fault_count=2,
        ),
        CustomRuleTestCase(
            description="central graph key construction passes",
            path="src/sqlbuild/integrations/dbt/_helpers/planning/graph_projection.py",
            source="key = GraphNodeKey(node_type='dbt', node_name='model')\n",
            expected_fault_count=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_dbt_code_when_checking_graph_projection_then_matches_contract(
    test_case: CustomRuleTestCase,
) -> None:
    result: RuleResult = evaluate_rule(
        rule=dbt_graph_projection,
        test_case=RuleCase(
            description=test_case.description,
            source=test_case.source,
            expected_fault_count=test_case.expected_fault_count,
            path=test_case.path,
            scope=test_case.scope,
            scope_root=test_case.scope_root,
            files=test_case.files,
        ),
    )

    assert result.fault_count == test_case.expected_fault_count


@pytest.mark.parametrize(
    "test_case",
    [
        CustomRuleTestCase(
            description="ad hoc selector parsing faults for each operation",
            path="src/sqlbuild/integrations/dbt/_helpers/selection/core.py",
            source="result = raw.startswith('+'), raw.lstrip('+')\n",
            expected_fault_count=2,
        ),
        CustomRuleTestCase(
            description="selector parsing outside the planner and dbt passes",
            path="src/sqlbuild/cli/commands/_helpers/selection.py",
            source="result = raw.startswith('+'), raw.lstrip('+')\n",
            expected_fault_count=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_selector_code_when_checking_marker_parsing_then_matches_contract(
    test_case: CustomRuleTestCase,
) -> None:
    result: RuleResult = evaluate_rule(
        rule=selector_marker_parsing,
        test_case=RuleCase(
            description=test_case.description,
            source=test_case.source,
            expected_fault_count=test_case.expected_fault_count,
            path=test_case.path,
            scope=test_case.scope,
            scope_root=test_case.scope_root,
            files=test_case.files,
        ),
    )

    assert result.fault_count == test_case.expected_fault_count


@pytest.mark.parametrize(
    "test_case",
    [
        CustomRuleTestCase(
            description="singular freshness import and call both fault",
            path="src/sqlbuild/example/main/build.py",
            source=dedent(
                """
                from sqlbuild.compiler.source_freshness.main.write import write_source_freshness_record

                write_source_freshness_record()
                """
            ),
            expected_fault_count=2,
        ),
        CustomRuleTestCase(
            description="batch freshness writer passes",
            path="src/sqlbuild/example/main/build.py",
            source="write_source_freshness_records()\n",
            expected_fault_count=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_freshness_code_when_checking_batch_write_then_matches_contract(
    test_case: CustomRuleTestCase,
) -> None:
    result: RuleResult = evaluate_rule(
        rule=source_freshness_batch_write,
        test_case=RuleCase(
            description=test_case.description,
            source=test_case.source,
            expected_fault_count=test_case.expected_fault_count,
            path=test_case.path,
            scope=test_case.scope,
            scope_root=test_case.scope_root,
            files=test_case.files,
        ),
    )

    assert result.fault_count == test_case.expected_fault_count


@pytest.mark.parametrize(
    "test_case",
    [
        CustomRuleTestCase(
            description="runtime freshness INSERT faults",
            path="src/sqlbuild/example/main/build.py",
            source="SOURCE_FRESHNESS = 'table'\nsql = 'INSERT INTO table VALUES (1)'\n",
            expected_fault_count=1,
        ),
        CustomRuleTestCase(
            description="adapter freshness INSERT passes",
            path="src/sqlbuild/adapters/example/classes/example_adapter.py",
            source="SOURCE_FRESHNESS = 'table'\nsql = 'INSERT INTO table VALUES (1)'\n",
            expected_fault_count=0,
        ),
        CustomRuleTestCase(
            description="tooling freshness INSERT faults",
            path="scripts/example/main/probe.py",
            source="SOURCE_FRESHNESS = 'table'\nsql = 'INSERT INTO table VALUES (1)'\n",
            expected_fault_count=1,
            scope="tooling",
            scope_root="scripts",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_freshness_code_when_checking_sql_ownership_then_matches_contract(
    test_case: CustomRuleTestCase,
) -> None:
    result: RuleResult = evaluate_rule(
        rule=source_freshness_sql_ownership,
        test_case=RuleCase(
            description=test_case.description,
            source=test_case.source,
            expected_fault_count=test_case.expected_fault_count,
            path=test_case.path,
            scope=test_case.scope,
            scope_root=test_case.scope_root,
            files=test_case.files,
        ),
    )

    assert result.fault_count == test_case.expected_fault_count


@pytest.mark.parametrize(
    "test_case",
    [
        CustomRuleTestCase(
            description="secondary macro import and call both fault",
            path="src/sqlbuild/example/main/build.py",
            source=dedent(
                """
                from sqlbuild.compiler.compile._helpers.render.user_macros import load_project_macros

                loaded = load_project_macros(())
                """
            ),
            expected_fault_count=2,
        ),
        CustomRuleTestCase(
            description="qualified secondary macro call faults",
            path="src/sqlbuild/example/main/build.py",
            source="loaded = macros.load_project_macros(())\n",
            expected_fault_count=1,
        ),
        CustomRuleTestCase(
            description="compile input macro load passes",
            path="src/sqlbuild/compiler/compile/_helpers/render/user_macros.py",
            source="loaded = load_project_macros(())\n",
            expected_fault_count=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_compile_code_when_checking_macro_load_site_then_matches_contract(
    test_case: CustomRuleTestCase,
) -> None:
    result: RuleResult = evaluate_rule(
        rule=single_macro_load_site,
        test_case=RuleCase(
            description=test_case.description,
            source=test_case.source,
            expected_fault_count=test_case.expected_fault_count,
            path=test_case.path,
            scope=test_case.scope,
            scope_root=test_case.scope_root,
            files=test_case.files,
        ),
    )

    assert result.fault_count == test_case.expected_fault_count


_EXECUTOR_PATH: str = "src/sqlbuild/executor/run/_helpers/example.py"


@pytest.mark.parametrize(
    "test_case",
    [
        CustomRuleTestCase(
            description="a result built failed by hand faults",
            path=_EXECUTOR_PATH,
            source="r = ModelExecutionResult(model_name='m', status=ExecutionStatus.FAILED)\n",
            expected_fault_count=1,
        ),
        CustomRuleTestCase(
            description="a status passed through faults",
            path=_EXECUTOR_PATH,
            source="r = SeedExecutionResult(seed_name='s', status=status)\n",
            expected_fault_count=1,
        ),
        CustomRuleTestCase(
            description="a conditional status with a failed branch faults",
            path=_EXECUTOR_PATH,
            source=(
                "r = models.LoadExecutionResult(\n"
                "    status=ExecutionStatus.SUCCESS if ok else ExecutionStatus.FAILED\n"
                ")\n"
            ),
            expected_fault_count=1,
        ),
        CustomRuleTestCase(
            description="a SQL test built with an error outcome faults",
            path=_EXECUTOR_PATH,
            source="r = SqlTestExecutionResult(test_name='t', outcome=SqlTestOutcome.ERROR)\n",
            expected_fault_count=1,
        ),
        CustomRuleTestCase(
            description="positional arguments and a splat without a status fault",
            path=_EXECUTOR_PATH,
            source=(
                "a = ModelExecutionResult('m', ExecutionStatus.FAILED)\n"
                "b = CloneItemResult(**fields)\n"
            ),
            expected_fault_count=2,
        ),
        CustomRuleTestCase(
            description="settled statuses, a splat beside one and failed_result pass",
            path=_EXECUTOR_PATH,
            source=(
                "a = ModelExecutionResult(model_name='m', status=ExecutionStatus.SUCCESS)\n"
                "b = PythonNodeExecutionResult(\n"
                "    status=PythonNodeStatus.SUCCESS if ok else PythonNodeStatus.SKIPPED\n"
                ")\n"
                "c = SqlTestExecutionResult(test_name='t', outcome=SqlTestOutcome.PASS)\n"
                "d = LoadExecutionResult(status=ExecutionStatus.SUCCESS, **fields)\n"
                "e = failed_result(ModelExecutionResult, reason='why', model_name='m')\n"
            ),
            expected_fault_count=0,
        ),
        CustomRuleTestCase(
            description="replacing a status or the reason faults, other fields pass",
            path=_EXECUTOR_PATH,
            source=(
                "a = replace(result, status=ExecutionStatus.FAILED)\n"
                "b = dataclasses.replace(result, error_message='why')\n"
                "c = replace(result, outcome=outcome)\n"
                "d = replace(result, rows_affected=1, status=ExecutionStatus.SKIPPED)\n"
                "e = replace(result, **history_fields)\n"
            ),
            expected_fault_count=3,
        ),
        CustomRuleTestCase(
            description="a record passed to a result or built directly faults",
            path=_EXECUTOR_PATH,
            source=(
                "a = ModelExecutionResult(model_name='m', status=ExecutionStatus.SUCCESS,"
                " failure=record)\n"
                "b = FailureRecord(node='model:m', code_path='x', reason='why')\n"
            ),
            expected_fault_count=2,
        ),
        CustomRuleTestCase(
            description="the failure record's owner builds records",
            path="src/sqlbuild/executor/scheduling/_helpers/failed_results.py",
            source=(
                "r = FailureRecord(node='model:m', code_path='x', reason='why')\n"
                "s = dataclasses.replace(target, failure=r, error_message=r.reason)\n"
            ),
            expected_fault_count=0,
        ),
        CustomRuleTestCase(
            description="an exempt function's replace passes only in its own file",
            path="src/sqlbuild/executor/scenario/_helpers/local/execution.py",
            source=(
                "def _with_local_assertion_check_error_codes(results):\n"
                "    return tuple(replace(r, error_code='E') for r in results)\n"
                "\n"
                "def _other(result):\n"
                "    return replace(result, error_code='E')\n"
            ),
            expected_fault_count=1,
        ),
        CustomRuleTestCase(
            description="code outside the executor is not checked",
            path="src/sqlbuild/adapters/example/summary.py",
            source="s = replace(summary, status=CostStatus.PARTIAL, message='m')\n",
            expected_fault_count=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_executor_code_when_checking_node_failure_records_then_matches_contract(
    test_case: CustomRuleTestCase,
) -> None:
    result: RuleResult = evaluate_rule(
        rule=node_failure_record,
        test_case=RuleCase(
            description=test_case.description,
            source=test_case.source,
            expected_fault_count=test_case.expected_fault_count,
            path=test_case.path,
            scope=test_case.scope,
            scope_root=test_case.scope_root,
            files=test_case.files,
        ),
    )

    assert result.fault_count == test_case.expected_fault_count
