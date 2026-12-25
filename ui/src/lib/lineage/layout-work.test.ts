import { Session } from 'node:inspector/promises';
import { afterAll, beforeAll, expect, it } from 'vitest';
import { withServerStatus } from '$lib/build-area/status-fixtures';
import type { CatalogNode } from '$lib/api';
import { tangledProjectNodes } from '$lib/api/mock/tangled-project';
import { folderGraph, folderTree, foldersInScope } from '@sqlstack/dagnet-ui/lineage/folder-graph';
import { plainGraph, runLayout } from '@sqlstack/dagnet-ui/lineage/layout-request';

// The layout worker's work on Lineage's Expand all for a project whose folders all wait on each other, which
// takes the compound path: function calls counted, not timed, as the page's work budgets count the page's.
// Since the layout left the page's thread, the page's budgets no longer see it; this does.

const session = new Session();
beforeAll(async () => {
	session.connect();
	await session.post('Profiler.enable');
}, 120_000);
afterAll(() => session.disconnect());

/** The calls `act` makes into the graph layout's code and dagre's. */
async function layoutCalls(act: () => void): Promise<number> {
	await session.post('Profiler.startPreciseCoverage', { callCount: true, detailed: false });
	try {
		act();
		const { result } = await session.post('Profiler.takePreciseCoverage');
		return result
			.filter((s) => /\/src\/lib\/lineage\/(layout|folder-graph|job-graph)\.ts|\/@dagrejs\/dagre\//.test(s.url))
			.reduce((sum, s) => sum + s.functions.reduce((n, f) => n + f.ranges[0].count, 0), 0);
	} finally {
		await session.post('Profiler.stopPreciseCoverage');
	}
}

it('lays out Expand all on the tangled project within its counted work', async () => {
	const template = withServerStatus({ key: 'model:orders', kind: 'table', path: 'sql/models/orders.sql', upstream: [], group: null, tags: [], stale: [], lastOutcome: null, lastBuild: null } as unknown as CatalogNode);
	const catalog = tangledProjectNodes(template);
	const tree = folderTree(catalog);
	const graph = folderGraph(catalog, foldersInScope(tree), { tree });
	const { nodes, edges } = plainGraph(graph.nodes, graph.edges);
	let laid: ReturnType<typeof runLayout> = [];
	const calls = await layoutCalls(() => (laid = runLayout({ kind: 'folder' }, nodes, edges)));
	expect(laid).toHaveLength(nodes.length);
	// Measured 44,748,304 calls: about 1% above.
	expect(calls).toBeGreaterThan(0);
	expect(calls).toBeLessThanOrEqual(45_196_000);
}, 120_000);
