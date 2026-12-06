//! Every place that resolves the providers a function injects is code the providers document lists under "Used by".

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::project_snapshot::constants::{CALENDAR_CONSUMER, CONSUMERS, SENSOR_CONSUMER};

/// Each file that resolves provider injection, with the consumer kinds whose functions it resolves it for.
const SITES: [(&str, &[&str]); 9] = [
    (
        "crates/sqlbuild-python-front/src/discovery/_helpers/python_files/imported_python_nodes.rs",
        &["loader", "asset", "check", "hook", "discover"],
    ),
    (
        "crates/sqlbuild-python-project/src/graph/_helpers/python_nodes/python_node_graph.rs",
        &["loader", "asset", "check"],
    ),
    (
        "crates/sqlbuild-python-front/src/discovery/_helpers/python_files/imported_providers.rs",
        &["event_exporter"],
    ),
    (
        "crates/sqlbuild-python-front/src/discovery/main/python_files/discover_materialization_files.rs",
        &["materialization"],
    ),
    (
        "src/sqlbuild/compiler/discovery/_helpers/filesystem/command_output_sinks.py",
        &["sink"],
    ),
    (
        "crates/sqlbuild-python-project/src/native_host/_helpers/orchestration_triggers.rs",
        &[CALENDAR_CONSUMER],
    ),
    (
        "crates/sqlbuild-python/src/bindings/_helpers/native_host/orchestration_sensors.rs",
        &[SENSOR_CONSUMER],
    ),
    (
        "crates/sqlbuild-python/src/bindings/_helpers/native_host/discover_runner.rs",
        &["discover"],
    ),
    // The providers document resolves sensors' and calendars' usages to list them; it injects nothing.
    (
        "crates/sqlbuild-python-project/src/project_snapshot/_helpers/snapshot/snapshot_providers.rs",
        &[],
    ),
];

/// Where injection is resolved: the shared resolver, in Rust by its import and in Python by a call.
// Without the path before it or a `;` after it, so a grouped `use` matches too.
const RUST_RESOLVER: &str = "provider_usages::provider_usages";
const RUST_DEFINITION: &str =
    "crates/sqlbuild-python-front/src/discovery/main/python_files/provider_usages.rs";
const PYTHON_RESOLVER: &str = "provider_usages(";

#[test]
fn given_every_place_that_resolves_injected_providers_then_the_providers_document_lists_its_code() {
    let root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found: BTreeSet<String> = BTreeSet::new();
    for (dir, extension) in [("crates", "rs"), ("src/sqlbuild", "py")] {
        for path in files(&root.join(dir), extension) {
            let text = std::fs::read_to_string(&path).expect("source file reads");
            let relative = path
                .strip_prefix(&root)
                .expect("under the repository")
                .to_string_lossy()
                .replace('\\', "/");
            // Tests name the resolver without resolving anything, as this one does.
            if relative.contains("/tests/") || relative.ends_with("/tests.rs") {
                continue;
            }
            let resolves = match extension {
                "rs" => relative != RUST_DEFINITION && text.contains(RUST_RESOLVER),
                _ => calls(&text, PYTHON_RESOLVER),
            };
            if resolves {
                found.insert(relative);
            }
        }
    }
    let sites: BTreeMap<&str, &[&str]> = SITES.into_iter().collect();
    let listed: BTreeSet<String> = sites.keys().map(|site| (*site).to_owned()).collect();
    assert_eq!(
        found, listed,
        "a file started or stopped resolving injected providers: list it in SITES with the kinds it resolves them for, \
         and make the providers document publish those kinds"
    );
    let published: BTreeSet<&str> = CONSUMERS
        .iter()
        .map(|(kind, _, _)| *kind)
        .chain([SENSOR_CONSUMER, CALENDAR_CONSUMER])
        .collect();
    let resolved: BTreeSet<&str> = sites
        .values()
        .flat_map(|kinds| kinds.iter().copied())
        .collect();
    assert_eq!(
        resolved, published,
        "every kind injection is resolved for must be listed under Used by, and every listed kind resolved somewhere"
    );
}

/// Every file under `dir` with `extension`, outside build output.
fn files(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut pending: Vec<PathBuf> = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in std::fs::read_dir(&next).expect("directory reads") {
            let path = entry.expect("directory entry reads").path();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if path.is_dir() {
                if !matches!(name, "target" | "node_modules" | "__pycache__") {
                    pending.push(path);
                }
            } else if path.extension().is_some_and(|found| found == extension) {
                found.push(path);
            }
        }
    }
    found
}

/// Whether Python `text` calls `function`, directly or through its module, not only defines it or a longer name ending in it.
fn calls(text: &str, function: &str) -> bool {
    text.match_indices(function).any(|(at, _)| {
        let before = &text[..at];
        let joined = before.ends_with(|c: char| c.is_alphanumeric() || c == '_');
        !joined && !before.trim_end().ends_with("def")
    })
}
