use std::collections::HashMap;

use serde_json::{Value, json};

use crate::run_on::main::read_local_refusal::read_local_refusal;

use crate::run_on::main::read_run_on_decisions::read_run_on_decisions;
use crate::run_on::main::with_run_on_json::with_run_on_json;
use crate::run_on::models::{LocalRefusal, MacroPlace, RunOnDecision, RunOnLayers};

/// A test that runs locally.
pub(super) fn local(name: &str) -> RunOnDecision {
    RunOnDecision {
        functions: Vec::new(),
        relied_on: Vec::new(),
        name: name.to_owned(),
        run_on: "local".to_owned(),
        refusals: Vec::new(),
    }
}

/// A test SQLBabel refuses at `line` of `stg_orders.sql` for `construct`.
pub(super) fn refused(name: &str, construct: &str, line: i64) -> RunOnDecision {
    RunOnDecision {
        functions: Vec::new(),
        relied_on: Vec::new(),
        name: name.to_owned(),
        run_on: "warehouse".to_owned(),
        refusals: vec![hash_refusal(construct, line)],
    }
}

/// SQLBabel's HASH refusal at `line` of `stg_orders.sql`.
fn hash_refusal(construct: &str, line: i64) -> LocalRefusal {
    LocalRefusal {
        category: "a known difference that isn't allowed".to_owned(),
        construct: construct.to_owned(),
        reason: "fn:HASH needs known divergence `hash`".to_owned(),
        code: Some("SBL0008".to_owned()),
        message: Some("HASH gives a different value in DuckDB".to_owned()),
        label: Some("DuckDB computes its own hash, never Snowflake's".to_owned()),
        notes: vec!["Equal inputs still get equal hashes within one run.".to_owned()],
        help: Some(
            "allow it for local tests in sqlbuild_project.toml with \
             `[testing.local] allow = { hash = true }`; `sqlbabel explain hash` says when it is safe"
                .to_owned(),
        ),
        path: Some("sql/models/staging/stg_orders.sql".to_owned()),
        line: Some(line),
        column: Some(3),
        width: 12,
        snippet: Some("  HASH(status) AS status_hash".to_owned()),
        snippet_column: None,
        expanded_from: None,
        macro_name: None,
        macro_place: None,
        generated: false,
    }
}

/// A test SQLBabel refuses without a place in any file.
pub(super) fn unplaced(name: &str) -> RunOnDecision {
    RunOnDecision {
        functions: Vec::new(),
        relied_on: Vec::new(),
        name: name.to_owned(),
        run_on: "warehouse".to_owned(),
        refusals: vec![LocalRefusal {
            category: "missing rule".to_owned(),
            construct: "node:method_call".to_owned(),
            reason: "no rule converts METHOD CALL".to_owned(),
            width: 1,
            ..LocalRefusal::default()
        }],
    }
}

/// Run-on layers from the flag, the target and settings.
pub(super) fn layers(
    flag: Option<&str>,
    target: Option<&str>,
    settings: Option<&str>,
) -> RunOnLayers {
    RunOnLayers {
        flag: flag.map(str::to_owned),
        target: target.map(str::to_owned),
        settings: settings.map(str::to_owned),
    }
}

/// A test refused in the output of `@py.status_hash`, placed at the call in the model file.
pub(super) fn refused_in_macro_output(name: &str) -> RunOnDecision {
    RunOnDecision {
        functions: Vec::new(),
        relied_on: Vec::new(),
        name: name.to_owned(),
        run_on: "warehouse".to_owned(),
        refusals: vec![LocalRefusal {
            column: Some(5),
            snippet: Some("  status, HASH(status) AS status_hash".to_owned()),
            snippet_column: Some(11),
            expanded_from: Some(
                "@py.status_hash at sql/models/staging/stg_orders.sql:12:5".to_owned(),
            ),
            ..hash_refusal("fn:HASH", 12)
        }],
    }
}

/// The JSON payload with run-on fields added, or the error as a JSON string.
pub(super) fn run_on_document(decisions: &[RunOnDecision]) -> Value {
    let payload: String = json!({
        "summary": {"total_count": 2},
        "checks": [{"name": "a"}, {"name": "b"}, {"name": "c"}],
    })
    .to_string();
    let local_count: usize = decisions
        .iter()
        .filter(|decision| decision.run_on == "local")
        .count();
    with_run_on_json(
        &payload,
        ("checks", &["name"]),
        decisions,
        (local_count, decisions.len() - local_count),
    )
    .and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string()))
    .unwrap_or_else(Value::String)
}

/// Each refusal's tests, code and line.
pub(super) fn refusal_digest(document: &Value) -> Value {
    Value::Array(
        document["refusals"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .map(|refusal| json!({"tests": refusal["tests"], "code": refusal["code"], "line": refusal["line"]}))
            .collect(),
    )
}

/// Each decision's reason and first refusal width, or `None` when the JSON is rejected.
pub(super) fn read_digest(runner_json: &str) -> Option<Vec<(Option<String>, i64)>> {
    let decisions: Vec<RunOnDecision> = read_run_on_decisions(runner_json).ok()?;
    let mut digest: Vec<(Option<String>, i64)> = Vec::new();
    for decision in &decisions {
        let width: i64 = decision.refusals.first().map_or(0, |refusal| refusal.width);
        digest.push((decision.reason(), width));
    }
    Some(digest)
}

/// A test refused in the output of `@sql.status_hash`, whose own file holds the refused HASH.
pub(super) fn refused_in_macro_source(name: &str) -> RunOnDecision {
    RunOnDecision {
        functions: Vec::new(),
        name: name.to_owned(),
        run_on: "warehouse".to_owned(),
        refusals: vec![LocalRefusal {
            macro_name: Some("@sql.status_hash".to_owned()),
            macro_place: Some(MacroPlace {
                path: "sql/macros/status_hash.sql".to_owned(),
                line: 3,
                column: 5,
                snippet: "    HASH(status)".to_owned(),
            }),
            ..refused_in_macro_output(name).refusals[0].clone()
        }],
        relied_on: Vec::new(),
    }
}

/// A test refused at `line` of `stg_orders.sql` for `construct`, with a different code.
pub(super) fn refused_with_code(name: &str, construct: &str, code: &str) -> RunOnDecision {
    let mut decision: RunOnDecision = refused(name, construct, 40);
    decision.refusals[0] = LocalRefusal {
        code: Some(code.to_owned()),
        message: Some(format!("{construct} has no DuckDB equivalent")),
        label: Some("no rule converts this function".to_owned()),
        notes: Vec::new(),
        help: None,
        snippet: Some("  IS_DOUBLE(payload) AS is_number".to_owned()),
        width: 17,
        ..decision.refusals[0].clone()
    };
    decision
}

/// One test per cause, about thirty causes: type conditions sharing three helps, known differences, missing rules, a guard, project functions and a generated construct.
pub(super) fn many_causes() -> Vec<RunOnDecision> {
    let helps: [&str; 3] = [
        "cast the operand to one of the types the label names",
        "declare the columns' Snowflake types in `sources/*.yml`",
        "convert the value to a wall time first with `CONVERT_TIMEZONE('UTC', col)`",
    ];
    let mut decisions: Vec<RunOnDecision> = Vec::new();
    let mut add = |name: String, refusal: LocalRefusal| {
        decisions.push(RunOnDecision {
            functions: Vec::new(),
            relied_on: Vec::new(),
            name,
            run_on: "warehouse".to_owned(),
            refusals: vec![refusal],
        });
    };
    for index in 0..20 {
        let function: String = format!("FN_{index:02}");
        add(
            format!("test_types_{index:02}"),
            LocalRefusal {
                category: "outside a rule's type conditions".to_owned(),
                construct: format!("fn:{function}"),
                code: Some("SBL0003".to_owned()),
                message: Some(format!("SQLBabel can't convert {function} for these types")),
                label: Some("TIMESTAMP_TZ".to_owned()),
                notes: vec!["a Snowflake TIMESTAMP_TZ stores each value's own UTC offset; DuckDB's TIMESTAMPTZ keeps only the instant".to_owned()],
                help: Some(helps[index % 3].to_owned()),
                path: Some(format!("sql/models/marts/model_{index:02}.sql")),
                line: Some(10),
                column: Some(3),
                width: 6,
                snippet: Some(format!("  {function}(created_at)")),
                ..LocalRefusal::default()
            },
        );
    }
    for key in ["hash", "random"] {
        add(
            format!("test_allow_{key}"),
            LocalRefusal {
                construct: format!("fn:{}", key.to_uppercase()),
                message: Some(format!(
                    "{} gives a different value in DuckDB",
                    key.to_uppercase()
                )),
                help: Some(format!(
                    "allow it with `[testing.local] allow = {{ {key} = true }}`"
                )),
                path: Some(format!("sql/models/marts/model_{key}.sql")),
                ..hash_refusal("fn:HASH", 5)
            },
        );
    }
    for index in 0..6 {
        add(
            format!("test_gap_{index}"),
            refused_with_code(
                &format!("test_gap_{index}"),
                &format!("FN_GAP_{index}"),
                "SBL0002",
            )
            .refusals[0]
                .clone(),
        );
    }
    for guard in [
        "json_fidelity",
        "date_text_spelling",
        "float_text",
        "time_submicro",
    ] {
        add(
            format!("test_guard_{guard}"),
            LocalRefusal {
                category: "SQLBabel guard".to_owned(),
                construct: guard.to_owned(),
                reason: format!("SQLBabel's guard {guard} raised in DuckDB"),
                width: 1,
                ..LocalRefusal::default()
            },
        );
    }
    for function in ["sku_family", "luhn_valid"] {
        add(
            format!("{function}__checks"),
            LocalRefusal {
                category: "project function".to_owned(),
                construct: function.to_owned(),
                reason: format!("the test calls project function {function}"),
                width: 1,
                ..LocalRefusal::default()
            },
        );
    }
    add(
        "test_generated".to_owned(),
        LocalRefusal {
            message: Some("SQLBabel can't convert JOIN for these types".to_owned()),
            path: Some("tests/sql/test_generated.yml".to_owned()),
            line: None,
            generated: true,
            notes: vec!["SQLBuild wrote this construct in the comparison it generates".to_owned()],
            ..hash_refusal("node:join", 1)
        },
    );
    decisions
}

/// A test only the project can fix, one also blocked by a tool gap, and one DuckDB failed on.
pub(super) fn fixable_gap_and_defect() -> Vec<RunOnDecision> {
    let fixable: LocalRefusal = many_causes()[0].refusals[0].clone();
    let gap: LocalRefusal =
        refused_with_code("test_mixed", "FN_GAP", "SBL0002").refusals[0].clone();
    let (_, defect) = read_local_refusal(HashMap::from([
        ("test".to_owned(), "test_defect".to_owned()),
        ("category".to_owned(), "DuckDB internal error".to_owned()),
        (
            "construct".to_owned(),
            "BoundReferenceExpression should not be used here yet!".to_owned(),
        ),
        (
            "reason".to_owned(),
            "DuckDB defect: it failed internally on the converted SQL: \
             BoundReferenceExpression should not be used here yet!"
                .to_owned(),
        ),
    ]));
    [
        ("test_fixable", vec![fixable.clone()]),
        ("test_mixed", vec![fixable, gap]),
        ("test_defect", vec![defect]),
    ]
    .into_iter()
    .map(|(name, refusals)| RunOnDecision {
        functions: Vec::new(),
        name: name.to_owned(),
        run_on: "warehouse".to_owned(),
        refusals,
        relied_on: Vec::new(),
    })
    .collect()
}
