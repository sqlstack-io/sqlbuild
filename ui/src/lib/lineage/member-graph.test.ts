import { withServerStatus } from '$lib/build-area/status-fixtures';
import { describe, expect, it } from 'vitest';
import type { CatalogNode, JobGroupMember, StaleReason } from '$lib/api';
import { layoutFolderGraph } from './folder-graph';
import { toggled, withOpen } from './member-expand';
import { bigGroupFile, bigGroupShape } from '$lib/api/mock/big-group';
import { declarationFolder, memberFolderTree } from './member-folders';
import {
	directWaits,
	edgeTitle,
	edgeWidth,
	innerId,
	layoutMemberGraph,
	litEdges,
	memberFolderBoxId,
	memberFolderCardId,
	memberGraph,
	memberLineage,
	memberLinks,
	memberNodeId,
	notWaitedLinks,
	waitLinks,
	memberReach,
	needsBuilding,
	pairKey,
	transitiveReduction,
	waitReasons,
	type MemberEdgeData,
	type MemberInfo
} from './member-graph';

const member = (jobKey: string, stage: number, waitsFor: string[] = []): JobGroupMember => ({
	jobKey,
	stage,
	upstream: waitsFor.map((k) => ({ jobKey: k, source: null })),
	reasons: []
});

function node(key: string, upstream: string[] = [], stale: StaleReason['reason'][] = []): CatalogNode {
	const reasons = stale.map((reason) => ({ reason, upstream: [], detail: '', since: '', change: 'definition' }) as unknown as StaleReason);
	return withServerStatus({ key, kind: 'table', path: `sql/models/${key.split(':')[1]}.sql`, upstream, group: null, tags: [], stale: reasons, lastOutcome: null, lastBuild: null } as unknown as CatalogNode);
}

// customers builds two staging models; orders reads both, through a source no member selects for one;
// shipments reads orders and stock; inventory has no lineage to shipments but the server orders it first.
const catalog = [
	node('model:stg_customers'),
	node('model:customer_dim', ['model:stg_customers'], ['changed']),
	node('source:raw_orders', ['model:customer_dim']),
	node('model:orders', ['model:stg_customers', 'source:raw_orders'], ['behind']),
	node('model:order_lines', ['model:orders', 'model:customer_dim'], ['changed']),
	node('model:shipments', ['model:order_lines'])
];
const members = [member('customers', 0), member('inventory', 0), member('orders', 1, ['customers']), member('shipments', 2, ['orders', 'inventory'])];
const nodesOf: Record<string, string[]> = {
	customers: ['model:stg_customers', 'model:customer_dim'],
	inventory: [],
	orders: ['model:orders', 'model:order_lines'],
	shipments: ['model:shipments']
};
const info = new Map<string, MemberInfo>(Object.entries(nodesOf).map(([k, nodes]) => [k, { nodeCount: nodes.length, lastRun: null, nodes }]));
const links = memberLinks(members, info, catalog);
const pairs = (edges: { source: string; target: string }[]) => edges.map((e) => `${e.source} > ${e.target}`);

describe('published wait reasons', () => {
	// The server's reasons for the same members: shipments waits for inventory with none, an ordering.
	const published = members.map((m) =>
		m.jobKey === 'orders'
			? { ...m, reasons: [{ upstreamJob: 'customers', fromNode: 'model:customer_dim', toNode: 'model:orders' }] }
			: m.jobKey === 'shipments'
				? { ...m, reasons: [{ upstreamJob: 'orders', fromNode: 'model:order_lines', toNode: 'model:shipments' }] }
				: m
	);

	it("uses the server's reasons, each wait keyed as the lineage derivation keys it", () => {
		const links = waitLinks(published, info, catalog);
		expect(links.get(pairKey('customers', 'orders'))).toEqual([{ from: 'model:customer_dim', to: 'model:orders' }]);
		expect(links.get(pairKey('orders', 'shipments'))).toEqual([{ from: 'model:order_lines', to: 'model:shipments' }]);
		expect(links.get(pairKey('inventory', 'shipments'))).toEqual([]);
	});

	it('draws a direct wait the server gives no reasons for dashed', () => {
		const { edges } = memberGraph(published, info, { catalog, links: waitLinks(published, info, catalog) });
		const style = (from: string, to: string) => String(edges.find((e) => e.source === memberNodeId(from) && e.target === memberNodeId(to))!.style);
		expect(style('inventory', 'shipments')).toContain('stroke-dasharray');
		expect(style('orders', 'shipments')).not.toContain('stroke-dasharray');
	});

	it('works them out from lineage for a snapshot that predates them', () => {
		const derived = waitLinks(members, info, catalog);
		expect(derived).toEqual(links);
		expect(derived.get(pairKey('customers', 'orders'))?.length).toBeGreaterThan(0);
	});
});

describe('upstreams a member does not wait for', () => {
	it("keeps the server's reasons for an excluded upstream apart from those for the jobs it waits for", () => {
		const ratings: JobGroupMember = {
			jobKey: 'ratings',
			stage: 1,
			upstream: [{ jobKey: 'orders', source: 'lineage' }],
			notWaitedFor: ['monitoring'],
			reasons: [
				{ upstreamJob: 'orders', fromNode: 'model:orders', toNode: 'model:ratings' },
				{ upstreamJob: 'monitoring', fromNode: 'model:alerts', toNode: 'model:ratings' }
			]
		};
		expect([...notWaitedLinks([ratings])]).toEqual([[pairKey('monitoring', 'ratings'), [{ from: 'model:alerts', to: 'model:ratings' }]]]);
	});

	it('draws one dashed edge per pair of drawn ends, and none where a real wait joins the same ends', () => {
		const reason = (up: string) => ({ upstreamJob: up, fromNode: `model:${up}`, toNode: 'model:x' });
		const grouped: JobGroupMember[] = [
			{ jobKey: 'up_a', stage: 0, upstream: [], reasons: [] },
			{ jobKey: 'up_b', stage: 0, upstream: [], reasons: [] },
			{ jobKey: 'c', stage: 1, upstream: [{ jobKey: 'up_a', source: 'lineage' }], notWaitedFor: ['up_b'], reasons: [reason('up_a'), reason('up_b')] },
			{ jobKey: 'd', stage: 1, upstream: [], notWaitedFor: ['up_a', 'up_b'], reasons: [reason('up_a'), reason('up_b')] }
		];
		const tree = memberFolderTree(grouped.map((m) => m.jobKey), (k) => (k.startsWith('up_') ? 'jobs/up' : `jobs/${k}`));
		const { edges } = memberGraph(grouped, new Map(), { folders: { tree, open: new Set() } });
		expect(edges.map((e) => [e.id.split(':')[0], e.target, (e.data as MemberEdgeData).pairs?.map((p) => p.from)])).toEqual([
			['wait', memberNodeId('c'), ['up_a']],
			['nowait', memberNodeId('d'), ['up_a', 'up_b']]
		]);
	});
});

describe('member links', () => {
	it('finds the node-level reasons for each wait, through nodes no member selects', () => {
		expect(links.get(pairKey('customers', 'orders'))).toEqual([
			{ from: 'model:stg_customers', to: 'model:orders' },
			{ from: 'model:customer_dim', to: 'model:orders' },
			{ from: 'model:customer_dim', to: 'model:order_lines' }
		]);
		expect(links.get(pairKey('orders', 'shipments'))).toEqual([{ from: 'model:order_lines', to: 'model:shipments' }]);
	});

	it('leaves a wait with no lineage between the members empty, and never counts lineage through another member', () => {
		expect(links.get(pairKey('inventory', 'shipments'))).toEqual([]);
		// shipments reads customer_dim only through orders' order_lines, so customers is not a reason for shipments.
		expect(links.has(pairKey('customers', 'shipments'))).toBe(false);
	});

	it('caps the reasons listed for a wait, counting the rest', () => {
		expect(waitReasons('orders', members, links, 2)).toEqual([{ upstream: 'customers', reasons: links.get(pairKey('customers', 'orders'))!.slice(0, 2), more: 1 }]);
	});

	it('lists what a member waits for, reaches through its waits, and feeds, as sqb lineage job_group: does', () => {
		const shipments = memberLineage('shipments', members, links);
		expect(shipments.waitsFor).toEqual([
			{ job: 'inventory', reasons: [], more: 0 },
			{ job: 'orders', reasons: [{ from: 'model:order_lines', to: 'model:shipments' }], more: 0 }
		]);
		expect(shipments.indirectlyWaitsFor).toEqual([{ job: 'customers', through: 'orders' }]);
		expect(shipments.feeds).toEqual([]);
		// customers feeds orders only: shipments reaches it through orders, so it isn't fed directly.
		const customers = memberLineage('customers', members, links, 1);
		expect(customers.waitsFor).toEqual([]);
		expect(customers.feeds).toEqual([{ job: 'orders', reasons: links.get(pairKey('customers', 'orders'))!.slice(0, 1), more: 2 }]);
	});

	it('links each member a feeder feeds through its own nodes, not the first link found', () => {
		const fanout = [member('orders', 0), member('invoices', 1, ['orders']), member('shipments', 1, ['orders'])];
		const fanoutCatalog = [node('model:orders'), node('model:order_lines', ['model:orders']), node('model:invoices', ['model:orders']), node('model:shipments', ['model:order_lines'])];
		const fanoutNodes = new Map<string, MemberInfo>([
			['orders', { nodes: ['model:orders', 'model:order_lines'] } as MemberInfo],
			['invoices', { nodes: ['model:invoices'] } as MemberInfo],
			['shipments', { nodes: ['model:shipments'] } as MemberInfo]
		]);
		expect(memberLineage('orders', fanout, memberLinks(fanout, fanoutNodes, fanoutCatalog)).feeds).toEqual([
			{ job: 'invoices', reasons: [{ from: 'model:orders', to: 'model:invoices' }], more: 0 },
			{ job: 'shipments', reasons: [{ from: 'model:order_lines', to: 'model:shipments' }], more: 0 }
		]);
	});

	it("lists an upstream a member reads without waiting for apart from its waits, with the links it reads through", () => {
		const excluded = [
			member('monitoring', 0),
			{ ...member('ratings', 0), notWaitedFor: ['monitoring'], reasons: [{ upstreamJob: 'monitoring', fromNode: 'model:checks', toNode: 'model:ratings' }] }
		];
		const lineage = memberLineage('ratings', excluded, new Map());
		expect(lineage.waitsFor).toEqual([]);
		expect(lineage.notWaitedFor).toEqual([{ job: 'monitoring', reasons: [{ from: 'model:checks', to: 'model:ratings' }], more: 0 }]);
		expect(memberLineage('monitoring', excluded, new Map()).feeds).toEqual([]);
	});
});

describe('member graph edges at the visible level', () => {
	it('draws one edge per pair of collapsed members, thicker and counted when many node links join them', () => {
		const { nodes, edges } = memberGraph(members, info, { catalog, links });
		expect(nodes.map((n) => n.type)).toEqual(['member', 'member', 'member', 'member']);
		expect(pairs(edges)).toEqual([
			`${memberNodeId('customers')} > ${memberNodeId('orders')}`,
			`${memberNodeId('orders')} > ${memberNodeId('shipments')}`,
			`${memberNodeId('inventory')} > ${memberNodeId('shipments')}`
		]);
		const [customers, , inventory] = edges.map((e) => e.data as MemberEdgeData);
		expect(customers.count).toBe(3);
		expect(String(edges[0].style)).toContain(`stroke-width: ${edgeWidth(3)}`);
		expect(edgeTitle(customers)).toBe('orders waits for customers: 3 node links');
		// A wait the lineage doesn't show stays a dashed edge between the cards.
		expect(inventory.count).toBe(0);
		expect(String(edges[2].style)).toContain('dasharray');
	});

	it('ends edges at the nodes inside an expanded member, still starting from collapsed members', () => {
		const { nodes, edges } = memberGraph(members, info, { catalog, links, expanded: new Set(['orders']) });
		const box = nodes.find((n) => n.id === memberNodeId('orders'))!;
		expect(box.type).toBe('memberBox');
		expect(nodes.filter((n) => n.parentId === box.id).map((n) => n.id)).toEqual([innerId('orders', 'model:orders'), innerId('orders', 'model:order_lines')]);
		// customers also feeds order_lines directly, but that edge follows from customers > orders >
		// order_lines, so only the first is drawn.
		expect(pairs(edges)).toEqual([
			`${memberNodeId('customers')} > ${innerId('orders', 'model:orders')}`,
			`${innerId('orders', 'model:order_lines')} > ${memberNodeId('shipments')}`,
			`${memberNodeId('inventory')} > ${memberNodeId('shipments')}`,
			// Lineage inside the expanded member.
			`${innerId('orders', 'model:orders')} > ${innerId('orders', 'model:order_lines')}`
		]);
		expect((edges[0].data as MemberEdgeData).count).toBe(2);
	});

	it('draws node to node between two expanded members', () => {
		const { edges } = memberGraph(members, info, { catalog, links, expanded: new Set(['customers', 'orders']) });
		expect(pairs(edges).filter((p) => p.startsWith(`in:customers`) && p.includes('in:orders'))).toEqual([
			`${innerId('customers', 'model:stg_customers')} > ${innerId('orders', 'model:orders')}`,
			`${innerId('customers', 'model:customer_dim')} > ${innerId('orders', 'model:orders')}`,
			`${innerId('customers', 'model:customer_dim')} > ${innerId('orders', 'model:order_lines')}`
		]);
	});

	it('keeps a member with no known nodes as a card, even when asked to expand it', () => {
		const { nodes } = memberGraph(members, info, { catalog, links, expanded: new Set(['inventory']) });
		expect(nodes.find((n) => n.id === memberNodeId('inventory'))).toMatchObject({ type: 'member', data: { expandable: false, expanded: false } });
	});

	it('draws every wait between cards without links, and nothing for a group without members', () => {
		expect(pairs(memberGraph(members, info).edges)).toHaveLength(3);
		expect(memberGraph([], new Map())).toEqual({ nodes: [], edges: [], fits: new Map() });
	});

	it('lays an expanded member out as a box around its nodes, upstream members to its left', () => {
		const { nodes, edges } = memberGraph(members, info, { catalog, links, expanded: new Set(['orders']) });
		const placed = layoutFolderGraph(nodes, edges);
		const at = (id: string) => placed.find((n) => n.id === id)!;
		const box = at(memberNodeId('orders'));
		const inner = at(innerId('orders', 'model:order_lines'));
		expect(box.width).toBeGreaterThanOrEqual(inner.position.x + 236);
		expect(box.height).toBeGreaterThan(inner.position.y);
		expect(at(memberNodeId('customers')).position.x).toBeLessThan(box.position.x);
		expect(at(memberNodeId('shipments')).position.x).toBeGreaterThan(box.position.x + box.width!);
	});
});

describe('member cards', () => {
	it('count the nodes needing a build: changed, and only behind', () => {
		const byKey = new Map(catalog.map((n) => [n.key, n]));
		expect(needsBuilding(nodesOf.orders, byKey)).toEqual({ changed: 1, behind: 1 });
		const { nodes } = memberGraph(members, info, { catalog, links });
		expect(nodes.find((n) => n.id === memberNodeId('customers'))!.data).toMatchObject({ jobKey: 'customers', nodeCount: 2, waitsFor: 0, needs: { changed: 1, behind: 0 } });
	});
});

describe('expand state', () => {
	it('opens a member, closes it again, and leaves others as they were', () => {
		const open = toggled(new Set(['customers']), 'orders');
		expect([...open]).toEqual(['customers', 'orders']);
		expect([...toggled(open, 'customers')]).toEqual(['orders']);
		expect([...withOpen(open, 'orders')]).toEqual(['customers', 'orders']);
	});
});

describe('a large group whose waits list every member upstream', () => {
	const shape = bigGroupShape();
	const big = shape.members.map((m) => member(m, 0, shape.waits.get(m)));
	const closure = [...shape.waits.values()].reduce((n, w) => n + w.length, 0);
	const reduction = [...shape.direct.values()].reduce((n, w) => n + w.length, 0);
	const ends = (e: { data?: unknown }) => e.data as MemberEdgeData;

	it('draws only the direct waits: the transitive reduction, far fewer than the waits listed', () => {
		const { edges } = memberGraph(big, new Map());
		expect(shape.members.length).toBeGreaterThanOrEqual(40);
		expect(edges).toHaveLength(reduction);
		expect(closure).toBeGreaterThan(4 * reduction);
		expect(edges.length).toBeLessThanOrEqual(2 * shape.members.length);
		expect(new Set(edges.map((e) => `${ends(e).from}>${ends(e).to}`))).toEqual(new Set([...shape.direct].flatMap(([m, ups]) => ups.map((u) => `${u}>${m}`))));
		expect(directWaits(big).direct).toEqual(shape.direct);
	});

	it('lights a member’s whole upstream and downstream, implied waits included', () => {
		const { nodes, edges } = memberGraph(big, new Map());
		const reach = memberReach(big);
		const focus = 'join_c';
		const lit = litEdges(memberNodeId(focus), edges, nodes, reach);
		const related = new Set([focus, ...reach.up.get(focus)!, ...reach.down.get(focus)!]);
		expect(reach.up.get(focus)).toEqual(new Set(shape.waits.get(focus)));
		for (const e of edges.filter((e) => lit.has(e.id))) expect(related.has(ends(e).from) && related.has(ends(e).to)).toBe(true);
		// Every member upstream is reached through lit edges, and the rest of the graph is dimmed.
		const litFrom = new Set(edges.filter((e) => lit.has(e.id)).map((e) => ends(e).from));
		for (const u of reach.up.get(focus)!) expect(litFrom.has(u)).toBe(true);
		expect(lit.size).toBeLessThan(edges.length);
		// Opened, the member is drawn as its box under the same id, and lights the same.
		const opened = nodes.map((n) => (n.id === memberNodeId(focus) ? { ...n, type: 'memberBox' } : n));
		expect(litEdges(memberNodeId(focus), edges, opened, reach)).toEqual(lit);
	});

	it('lists a member’s direct waits first, then each implied one with the wait it comes through', () => {
		const waits = waitReasons('clean_a', big, new Map());
		const direct = shape.direct.get('clean_a')!;
		expect(waits.filter((w) => w.through === undefined).map((w) => w.upstream)).toEqual(direct);
		const implied = waits.filter((w) => w.through !== undefined);
		expect(implied.map((w) => w.upstream).sort()).toEqual(shape.waits.get('clean_a')!.filter((u) => !direct.includes(u)).sort());
		for (const w of implied) expect(direct).toContain(w.through);
		expect(waits.findIndex((w) => w.through !== undefined)).toBe(direct.length);
	});

	it('puts members with no waits either way in a compact block under the graph', () => {
		const { nodes, edges } = memberGraph(big, new Map());
		const placed = layoutMemberGraph(nodes, edges);
		const at = (m: string) => placed.find((n) => n.id === memberNodeId(m))!.position;
		const graphBottom = Math.max(...shape.members.filter((m) => !shape.alone.includes(m)).map((m) => at(m).y));
		const block = shape.alone.map(at);
		for (const p of block) expect(p.y).toBeGreaterThan(graphBottom);
		expect(new Set(block.map((p) => p.y)).size).toBe(1);
	});
});

describe('transitive reduction', () => {
	const e = (source: string, target: string) => ({ source, target });
	it('drops an edge a longer path implies, keeps what only it joins, and survives a cycle', () => {
		expect(transitiveReduction([e('a', 'c'), e('a', 'b'), e('b', 'c')])).toEqual([e('a', 'b'), e('b', 'c')]);
		expect(transitiveReduction([e('a', 'b'), e('c', 'b')])).toHaveLength(2);
		expect(transitiveReduction([e('a', 'b'), e('b', 'a'), e('a', 'c'), e('b', 'c')])).toHaveLength(3);
		expect(transitiveReduction([e('a', 'c'), e('a', 'b'), e('b', 'c')], (x) => x.source !== 'a' || x.target !== 'c')).toHaveLength(3);
	});
});

describe('a folder of members that holds folders of its own', () => {
	// orders holds one job of its own and two subfolders of twelve each, 25 jobs in all, beside a seeds folder.
	const keys = ['orders_job', ...['online', 'retail'].flatMap((f) => Array.from({ length: 12 }, (_, i) => `${f}_${i}`)), 'seeds_a', 'seeds_b'];
	const folderOf = (k: string) => (k === 'orders_job' ? 'jobs/orders' : k.startsWith('seeds') ? 'jobs/seeds' : `jobs/orders/${k.split('_')[0]}`);
	const members = keys.map((k) => member(k, 0, []));
	const tree = memberFolderTree(keys, folderOf);

	it('opened, draws its subfolders inside its box, so every job it counts is drawn', () => {
		const { nodes } = memberGraph(members, new Map(), { folders: { tree, open: new Set(['jobs/orders']) } });
		const ids = new Set(nodes.map((n) => n.id));
		// Every node's parent is drawn: Svelte Flow loses a node whose parent it can't find.
		expect(nodes.filter((n) => n.parentId && !ids.has(n.parentId)).map((n) => n.id)).toEqual([]);
		const box = memberFolderBoxId('jobs/orders');
		expect(nodes.filter((n) => n.parentId === box).map((n) => n.id).sort()).toEqual([memberFolderCardId('jobs/orders/retail'), memberFolderCardId('jobs/orders/online'), memberNodeId('orders_job')].sort());
		const counted = nodes.filter((n) => n.parentId === box).reduce((sum, n) => sum + (n.type === 'jobFolder' ? (n.data as { count: number }).count : 1), 0);
		expect(counted).toBe(25);
	});

	it('opened all the way down, draws every job, each inside its own folder', () => {
		const { nodes } = memberGraph(members, new Map(), { folders: { tree, open: new Set(tree.folders.keys()) } });
		const ids = new Set(nodes.map((n) => n.id));
		expect(nodes.filter((n) => n.parentId && !ids.has(n.parentId)).map((n) => n.id)).toEqual([]);
		expect(nodes.filter((n) => n.type === 'member')).toHaveLength(27);
		expect(nodes.find((n) => n.id === memberNodeId('online_3'))!.parentId).toBe(memberFolderBoxId('jobs/orders/online'));
		expect(nodes.find((n) => n.id === memberFolderBoxId('jobs/orders/online'))!.parentId).toBe(memberFolderBoxId('jobs/orders'));
	});
});

describe('a large group drawn by the folders its members are declared in', () => {
	const shape = bigGroupShape();
	const big = shape.members.map((m) => member(m, 0, shape.waits.get(m)));
	const tree = memberFolderTree(shape.members, (m) => declarationFolder(bigGroupFile(m)));
	const stages = ['stage', 'clean', 'join', 'enrich', 'aggregate', 'publish', 'housekeeping'].map((s) => `jobs/warehouse/${s}`);

	it('draws each closed folder as one card, a lone member as its own card, and one line per pair of cards', () => {
		const { nodes, edges } = memberGraph(big, new Map(), { folders: { tree, open: new Set() } });
		expect(nodes.filter((n) => n.type === 'jobFolder').map((n) => n.id).sort()).toEqual(stages.map(memberFolderCardId).sort());
		// load_a and publish_e are each alone in their folder, so they are drawn as themselves.
		expect(nodes.filter((n) => n.type === 'member').map((n) => n.id).sort()).toEqual([memberNodeId('load_a'), memberNodeId('publish_e')].sort());
		const pairs = edges.map((e) => `${e.source} > ${e.target}`).sort();
		const card = (s: string) => memberFolderCardId(`jobs/warehouse/${s}`);
		expect(pairs).toEqual(
			[
				`${memberNodeId('load_a')} > ${card('stage')}`,
				...['stage', 'clean', 'join', 'enrich', 'aggregate'].map((s, i, all) => `${card(s)} > ${card(all[i + 1] ?? 'publish')}`),
				`${card('aggregate')} > ${memberNodeId('publish_e')}`
			].sort()
		);
		// The line between two folders stands for every wait between their members, and lights with them.
		const stageToClean = edges.find((e) => e.source === card('stage') && e.target === card('clean'))!;
		expect((stageToClean.data as MemberEdgeData).pairs).toHaveLength(10);
	});

	it('draws an open folder as a box around its members, with the lines between members again', () => {
		const { nodes, edges } = memberGraph(big, new Map(), { folders: { tree, open: new Set(tree.folders.keys()) } });
		expect(nodes.filter((n) => n.parentId === memberFolderBoxId('jobs/warehouse/clean')).map((n) => n.id)).toEqual(['clean_a', 'clean_b', 'clean_c', 'clean_d', 'clean_e'].map(memberNodeId));
		expect(edges).toHaveLength([...shape.direct.values()].reduce((n, w) => n + w.length, 0));
	});
});

describe('folders that would wait in a loop drawn closed', () => {
	// orders holds a job that feeds billing and one that reads it; billing reads the first and feeds the second.
	// archive waits for nothing and nothing waits for it.
	const members = [
		member('orders_load', 0),
		member('billing_post', 1, ['orders_load']),
		member('billing_close', 1, ['orders_load']),
		member('orders_report', 2, ['billing_post']),
		member('archive_a', 0),
		member('archive_b', 0)
	];
	const folderOf = (k: string) => `jobs/${k.split('_')[0]}`;
	const tree = memberFolderTree(members.map((m) => m.jobKey), folderOf);
	/** Each node's place on the canvas, its boxes' positions added in. */
	const absolute = (nodes: ReturnType<typeof layoutMemberGraph>) => {
		const byId = new Map(nodes.map((n) => [n.id, n]));
		const x = (id: string): number => {
			const n = byId.get(id)!;
			return n.position.x + (n.parentId ? x(n.parentId) : 0);
		};
		return x;
	};

	it('stay closed: nothing opens for a loop', () => {
		const ids = new Set(memberGraph(members, new Map(), { folders: { tree, open: new Set() } }).nodes.map((n) => n.id));
		expect([memberFolderCardId('jobs/orders'), memberFolderCardId('jobs/billing'), memberFolderCardId('jobs/archive')].map((id) => ids.has(id))).toEqual([true, true, true]);
		expect([...ids].some((id) => id.startsWith(memberFolderBoxId('')))).toBe(false);
	});

	it('opened by a person, draw every wait left to right, with no box over another card', () => {
		const { nodes, edges } = memberGraph(members, new Map(), { folders: { tree, open: new Set(['jobs/orders', 'jobs/billing']) } });
		const laid = layoutMemberGraph(nodes, edges);
		const x = absolute(laid);
		for (const e of edges) expect(x(e.source), `${e.source} before ${e.target}`).toBeLessThan(x(e.target));
		// The open folders and the closed card never overlap.
		const top = laid.filter((n) => !n.parentId).map((n) => ({ id: n.id, x: n.position.x, y: n.position.y, w: n.width ?? 236, h: n.height ?? 61 }));
		for (const a of top) for (const b of top) if (a !== b) expect(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y, `${a.id} and ${b.id} overlap`).toBe(true);
	});

	it('open only the level a person opened, though a subfolder still loops', () => {
		// orders' loop with billing runs through its daily folder; opening orders leaves daily closed too.
		const deep = [...members.filter((m) => !m.jobKey.startsWith('orders')), member('daily_load', 0), member('daily_report', 2, ['billing_post']), member('weekly_a', 0), member('weekly_b', 0)];
		const at = (k: string) => (k.startsWith('daily') ? 'jobs/orders/daily' : k.startsWith('weekly') ? 'jobs/orders/weekly' : folderOf(k));
		const billing = deep.map((m) => (m.jobKey.startsWith('billing') ? member(m.jobKey, 1, ['daily_load']) : m));
		const t = memberFolderTree(billing.map((m) => m.jobKey), at);
		const ids = new Set(memberGraph(billing, new Map(), { folders: { tree: t, open: new Set(['jobs/orders']) } }).nodes.map((n) => n.id));
		expect([memberFolderBoxId('jobs/orders'), memberFolderCardId('jobs/orders/daily'), memberFolderCardId('jobs/orders/weekly')].map((id) => ids.has(id))).toEqual([true, true, true]);
	});

	it("draws a closed folder's waits both ways as one two-way edge", () => {
		const { nodes, edges } = memberGraph(members, new Map(), { folders: { tree, open: new Set(['jobs/billing']) } });
		expect(nodes.some((n) => n.id === memberFolderCardId('jobs/orders'))).toBe(true);
		const card = memberFolderCardId('jobs/orders');
		const post = memberNodeId('billing_post');
		const between = edges.filter((e) => [e.source, e.target].includes(card) && [e.source, e.target].includes(post));
		expect(between).toHaveLength(1);
		expect(between[0].data).toMatchObject({ back: expect.any(Number) });
		expect(between[0].data?.title).toMatch(/orders.*billing_post.*;.*billing_post.*orders|billing_post.*orders.*;.*orders.*billing_post/);
		expect(edges.map((e) => `${e.source}>${e.target}`)).toContain(`${card}>${memberNodeId('billing_close')}`);
	});

	it('keeps every wait in a loop that runs through an opened member, not only loops between cards', () => {
		// orders_load feeds billing_post's first two nodes, and billing_post's last node feeds orders_report.
		// With orders closed, its card feeds post_a and post_b, and post_c feeds it back: post_b's link
		// looks implied by post_a → post_b, but it sits in the loop card → post_b → post_c → card.
		const lineage = [node('model:load'), node('model:post_a', ['model:load']), node('model:post_b', ['model:post_a', 'model:load']), node('model:post_c', ['model:post_b']), node('model:report', ['model:post_c'])];
		const own: Record<string, string[]> = { orders_load: ['model:load'], billing_post: ['model:post_a', 'model:post_b', 'model:post_c'], billing_close: [], orders_report: ['model:report'], archive_a: [], archive_b: [] };
		const facts = new Map<string, MemberInfo>(Object.entries(own).map(([k, nodes]) => [k, { nodeCount: nodes.length, lastRun: null, nodes }]));
		const { edges } = memberGraph(members, facts, { catalog: lineage, links: memberLinks(members, facts, lineage), expanded: new Set(['billing_post']), folders: { tree, open: new Set(['jobs/billing']) } });
		const card = memberFolderCardId('jobs/orders');
		const inner = (key: string) => innerId('billing_post', key);
		expect(pairs(edges)).toEqual(expect.arrayContaining([`${card} > ${inner('model:post_a')}`, `${card} > ${inner('model:post_b')}`, `${inner('model:post_c')} > ${card}`]));
	});
});
