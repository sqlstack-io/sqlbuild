use crate::selector::_helpers::json::quoted;
use crate::selector::main::selection_json::selection_json;

/// Selections covering every kind, every S-code this parser refuses with, `+` on either side, paths, comma parts,
/// whitespace and text JavaScript counts in UTF-16 units.
const INPUTS: [&str; 52] = [
    "",
    "  \t ",
    "stg_orders",
    "stg_orders+",
    "+stg_orders",
    "+stg_orders+",
    "++stg_orders++",
    "models/staging",
    "/models/staging/",
    "sql/models/staging+",
    "seed:countries",
    "source:raw.orders",
    "load:raw_orders",
    "tag:finance",
    "+tag:finance+",
    "path:sql/models/staging",
    "test:test_orders",
    "job:daily",
    "job_group:nightly",
    "jobpath:finance/",
    "kind:model",
    "audit:orders_not_null",
    "run:9d21",
    "failed:9d21",
    "skipped:9d21",
    "asset:refund_feed",
    "loader:raw_orders",
    "check:fresh_orders",
    "tag:a:b",
    "stg_orders~fct_orders",
    "+stg_orders~fct_orders+",
    "stg_orders~",
    "~fct_orders",
    " ~ ",
    "a,,b",
    ",",
    "a,",
    "a+b",
    "+a+b+",
    "+",
    "++",
    "foo:bar",
    ":orders",
    "tag:",
    "+tag:+",
    "tag:finance,models/staging",
    "tag:a,+b+,c~d",
    "a  b\tc\nd",
    "  stg_orders+  fct_orders ",
    "tag:café+ fct_orders",
    "tag:\u{1f986},b",
    "say\"hi\\",
];

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../ui/src/lib/selection/selector-corpus.json"
);

/// The corpus as the fixture holds it: one case per line, each its input's text and the tokens this parser reads.
fn corpus() -> String {
    let cases: Vec<String> = INPUTS
        .iter()
        .map(|input| {
            format!(
                "{{\"input\":{},\"tokens\":{}}}",
                quoted(input),
                selection_json(input)
            )
        })
        .collect();
    format!("[\n{}\n]\n", cases.join(",\n"))
}

#[test]
fn the_ui_corpus_is_what_this_parser_reads() {
    let expected: String = corpus();
    if std::env::var_os("SQB_UPDATE_SELECTOR_CORPUS").is_some() {
        std::fs::write(FIXTURE, &expected).expect("the corpus fixture is writable");
        return;
    }
    let committed: String = std::fs::read_to_string(FIXTURE).unwrap_or_default();
    assert!(
        committed == expected,
        "ui/src/lib/selection/selector-corpus.json is out of date: run `make ui-selector-wasm`"
    );
}
