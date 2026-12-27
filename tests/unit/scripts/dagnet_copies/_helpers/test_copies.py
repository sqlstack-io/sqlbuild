from pathlib import Path

import pytest

from scripts.dagnet_copies._helpers.copies import copy_errors
from tests.unit.scripts.dagnet_copies._helpers._test_types import DagnetCopiesTestCase
from tests.unit.scripts.dagnet_copies._helpers.helpers import write

_DAGNET_UI: str = """
/** The directories among `dirs` holding a node that doesn't `belong` there. */
export function inexactDirs(nodes: readonly Node[], dirs: ReadonlySet<string>, belongs: (n: Node, dir: string) => boolean): Set<string> {
	const inexact = new Set<string>();
	for (const n of nodes) {
		const parts = dirOf(n.path).split('/');
		for (let i = 1; i <= parts.length; i++) {
			const dir = parts.slice(0, i).join('/');
			if (dirs.has(dir) && !belongs(n, dir)) inexact.add(dir);
		}
	}
	return inexact;
}
"""

_DAGNET_UI_RENAMED_AND_REWRAPPED: str = """
export function overSelectedFolders(
	items: readonly Item[],
	folders: ReadonlySet<string>,
	inside: (item: Item, folder: string) => boolean
): Set<string> {
	const found = new Set<string>();
	for (const item of items) {
		const segments = parentOf(item.file).split('/');
		for (let depth = 1; depth <= segments.length; depth++) {
			const folder = segments.slice(0, depth).join('/');
			if (folders.has(folder) && !inside(item, folder)) found.add(folder);
		}
	}
	return found;
}
"""

_OTHER_UI_OF_THE_SAME_SIZE: str = """
export function folderCounts(items: readonly Item[], limit: number): Map<string, number> {
	const counts = new Map<string, number>();
	items.forEach((item) => counts.set(item.folder, (counts.get(item.folder) ?? 0) + 1));
	const sorted = [...counts].sort(([a, x], [b, y]) => y - x || a.localeCompare(b));
	if (sorted.length > limit) return new Map(sorted.slice(0, limit));
	return new Map(sorted);
}
"""

_DAGNET_RUST: str = """
pub(crate) fn run_rows(rows: Vec<Row>, limit: usize) -> Result<Vec<RunRow>, ControlError> {
    let mut runs = Vec::with_capacity(rows.len().min(limit));
    for row in rows.into_iter().take(limit) {
        let run_id = row["run_id"].as_str().ok_or(ControlError::Corrupt("run_id"))?.to_string();
        let status = row["status"].as_str().unwrap_or("unknown").to_string();
        let started_at = row["started_at"].as_str().map(str::to_string);
        let ended_at = row["ended_at"].as_str().map(str::to_string);
        let attempts = row["attempts"].as_i64().unwrap_or(0);
        if attempts < 0 {
            return Err(ControlError::Corrupt("attempts"));
        }
        runs.push(RunRow { run_id, status, started_at, ended_at, attempts });
    }
    runs.sort_by(|left, right| right.started_at.cmp(&left.started_at).then(left.run_id.cmp(&right.run_id)));
    Ok(runs)
}
"""

_RENAMED_RUST: str = """
pub(crate) fn node_history(records: Vec<Row>, cap: usize) -> Result<Vec<History>, StoreError> {
    let mut out = Vec::with_capacity(records.len().min(cap));
    for record in records.into_iter().take(cap) {
        let id = record["id"].as_str().ok_or(StoreError::Broken("id"))?.to_string();
        let state = record["state"].as_str().unwrap_or("pending").to_string();
        let began = record["began"].as_str().map(str::to_string);
        let finished = record["finished"].as_str().map(str::to_string);
        let tries = record["tries"].as_i64().unwrap_or(0);
        if tries < 0 {
            return Err(StoreError::Broken("tries"));
        }
        out.push(History { id, state, began, finished, tries });
    }
    out.sort_by(|a, b| b.began.cmp(&a.began).then(a.id.cmp(&b.id)));
    Ok(out)
}
"""

_HANDLER: str = """
async fn history_page(
    State(store): State<ControlStore>,
    Extension(reader): Extension<Reader>,
    Path((location, target)): Path<(Uuid, String)>,
    Query(options): Query<HistoryOptions>,
) -> Result<Json<HistoryPage>, StoreError> {
    let access = authorize(&store, &reader, (location, &target)).await?;
    let cap = options.limit.unwrap_or(100);
    let records = list_records(&store, &access, options.before).await?;
    BODY
    Ok(Json(HistoryPage { records: out, limit: cap }))
}
"""

_UI_PATH: str = "ui/src/lib/folders.ts"
_RUST_PATH: str = "crates/sqlbuild-demo/src/history.rs"
_UI_COPY: str = (
    f"{_UI_PATH} overSelectedFolders copies DagNet's dagnet/ui/packages/dagnet-ui/src/folders.ts inexactDirs (1.00); "
    "call DagNet's instead, or list it in scripts/dagnet_copies/allowed.toml with its reason"
)
_RUST_COPY: str = (
    f"{_RUST_PATH} node_history copies DagNet's dagnet/crates/dagnet-server/src/runs.rs run_rows (1.00); "
    "call DagNet's instead, or list it in scripts/dagnet_copies/allowed.toml with its reason"
)


@pytest.mark.parametrize(
    "test_case",
    [
        DagnetCopiesTestCase(
            description="a host argument and an extra predicate still leave the same named helper",
            sqlbuild_files=(
                (
                    _UI_PATH,
                    _DAGNET_UI.replace("belongs(n, dir)", "belongs(n, dir, extra) && dir.length"),
                ),
            ),
            allowed="",
            expected_errors=(
                f"{_UI_PATH} inexactDirs copies DagNet's dagnet/ui/packages/dagnet-ui/src/folders.ts inexactDirs (0.87); "
                "call DagNet's instead, or list it in scripts/dagnet_copies/allowed.toml with its reason",
            ),
        ),
        DagnetCopiesTestCase(
            description="a direct forwarding export fails but an adapter that supplies a host argument passes",
            sqlbuild_files=(
                (
                    _UI_PATH,
                    "import { health as read } from '@sqlstack/dagnet-ui/scheduler';\n"
                    "export const health = (x: Wire['Status']): Health => read(x);\n"
                    "export const scoped = (x: Wire['Status']): Health => read(x, scope);",
                ),
            ),
            allowed="",
            expected_errors=(f"{_UI_PATH} health only forwards to read; import it directly",),
        ),
        DagnetCopiesTestCase(
            description="a renamed, rewrapped copy of a dagnet-ui function fails",
            sqlbuild_files=((_UI_PATH, _DAGNET_UI_RENAMED_AND_REWRAPPED),),
            allowed="",
            expected_errors=(_UI_COPY,),
        ),
        DagnetCopiesTestCase(
            description="a renamed copy of a DagNet Rust function fails",
            sqlbuild_files=((_RUST_PATH, _RENAMED_RUST),),
            allowed="",
            expected_errors=(_RUST_COPY,),
        ),
        DagnetCopiesTestCase(
            description="a helper inlined inside a larger handler fails even without its Ok wrapper",
            sqlbuild_files=(
                (
                    _RUST_PATH,
                    _HANDLER.replace("BODY", _RENAMED_RUST.split("{", 1)[1].split("Ok(out)")[0]),
                ),
            ),
            allowed="",
            expected_errors=(_RUST_COPY.replace("node_history", "history_page"),),
        ),
        DagnetCopiesTestCase(
            description="a handler that calls the shared helper passes",
            sqlbuild_files=(
                (_RUST_PATH, _HANDLER.replace("BODY", "let out = run_rows(records, cap)?;")),
            ),
            allowed="",
            expected_errors=(),
        ),
        DagnetCopiesTestCase(
            description="SQLBuild's own code of the same size passes",
            sqlbuild_files=((_UI_PATH, _OTHER_UI_OF_THE_SAME_SIZE),),
            allowed="",
            expected_errors=(),
        ),
        DagnetCopiesTestCase(
            description="a listed copy passes",
            sqlbuild_files=((_UI_PATH, _DAGNET_UI_RENAMED_AND_REWRAPPED),),
            allowed=f'[[allowed]]\npath = "{_UI_PATH}"\nfunction = "overSelectedFolders"\nreason = "private in DagNet"\n',
            expected_errors=(),
        ),
        DagnetCopiesTestCase(
            description="a listed copy that no longer matches fails",
            sqlbuild_files=((_UI_PATH, _OTHER_UI_OF_THE_SAME_SIZE),),
            allowed=f'[[allowed]]\npath = "{_UI_PATH}"\nfunction = "folderCounts"\nreason = "private in DagNet"\n',
            expected_errors=(
                f"{_UI_PATH} folderCounts no longer copies a DagNet function; "
                "remove it from scripts/dagnet_copies/allowed.toml",
            ),
        ),
        DagnetCopiesTestCase(
            description="a listed copy without a reason fails",
            sqlbuild_files=((_UI_PATH, _DAGNET_UI_RENAMED_AND_REWRAPPED),),
            allowed=f'[[allowed]]\npath = "{_UI_PATH}"\nfunction = "overSelectedFolders"\n',
            expected_errors=("allowed entry 1 needs reason", _UI_COPY),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sqlbuild_and_dagnet_sources_when_compared_then_unlisted_copies_fail(
    tmp_path: Path, test_case: DagnetCopiesTestCase
) -> None:
    dagnet: Path = tmp_path / "dagnet"
    write(dagnet / "ui/packages/dagnet-ui/src/folders.ts", _DAGNET_UI)
    write(dagnet / "crates/dagnet-server/src/runs.rs", _DAGNET_RUST)
    root: Path = tmp_path / "sqlbuild"
    write(root / "scripts/dagnet_copies/allowed.toml", test_case.allowed)
    (root / "crates/sqlbuild-demo/src").mkdir(parents=True)
    for path, text in test_case.sqlbuild_files:
        write(root / path, text)

    assert copy_errors(root=root, dagnet=dagnet) == test_case.expected_errors
