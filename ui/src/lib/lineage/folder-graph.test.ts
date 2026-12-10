import { withServerStatus } from '$lib/build-area/status-fixtures';
import { describe, expect, it } from 'vitest';
import type { Node } from '@xyflow/svelte';
import type { CatalogNode } from '$lib/api';
import { MAX_DRAWN, MORE_ID, fitOpenFolders, folderGraph, folderTree, layoutFolderGraph, tooManyToDraw, withFolderClosed, withFoldersOpen } from './folder-graph';

function node(key: string, path: string, upstream: string[] = [], extra: Partial<CatalogNode> = {}): CatalogNode {
	const kind = key.startsWith('source:') ? 'source' : key.startsWith('seed:') ? 'seed' : 'table';
	return withServerStatus({ key, kind, path, upstream, group: null, tags: [], stale: [], lastOutcome: null, lastBuild: { builtAt: '2026-11-07T06:00:00Z' }, ...extra } as CatalogNode);
}

const nodes = [
	node('source:shop__orders', 'sql/sources/shop.yml'),
	node('source:shop__customers', 'sql/sources/shop.yml'),
	node('model:stg_orders', 'sql/models/staging/shop/stg_orders.sql', ['source:shop__orders']),
	node('model:stg_customers', 'sql/models/staging/crm/stg_customers.sql', ['source:shop__customers'], { stale: [{ reason: 'behind', upstream: [], detail: '', since: '' }] }),
	node('model:orders', 'sql/models/marts/orders.sql', ['model:stg_orders', 'model:stg_customers'], { lastOutcome: 'failed' }),
	node('model:order_totals', 'sql/models/marts/order_totals.sql', ['model:orders']),
	node('model:pick_lists', 'sql/models/orders/fulfilment/staging/pick_lists.sql', ['model:orders'])
];
const ids = (graph: { nodes: Node[] }) => graph.nodes.map((n) => [n.id, n.parentId ?? null]);

describe('folder tree', () => {
	it('merges a folder whose only content is one subfolder into it', () => {
		const tree = folderTree(nodes);
		expect(tree.roots).toEqual(['sources/shop', 'staging', 'marts', 'orders/fulfilment/staging']);
		expect(tree.folders.get('staging')?.folders).toEqual(['staging/shop', 'staging/crm']);
		expect(tree.folders.get('staging/crm')?.label).toBe('crm');
		expect(tree.chains.get('model:stg_orders')).toEqual(['staging', 'staging/shop']);
	});

	it('opens every folder around a node, and closes a folder with the folders inside it', () => {
		const tree = folderTree(nodes);
		const open = withFoldersOpen(tree, 'model:stg_customers', new Set(['marts']));
		expect([...open].sort()).toEqual(['marts', 'staging', 'staging/crm']);
		expect([...withFolderClosed(open, 'staging')]).toEqual(['marts']);
	});
});

describe('folder graph', () => {
	it('draws each closed top folder as a card, with one edge per folder pair and none inside a folder', () => {
		const graph = folderGraph(nodes, new Set());
		expect(ids(graph)).toEqual([
			['group:sources/shop', null],
			['group:staging', null],
			['group:marts', null],
			['group:orders/fulfilment/staging', null]
		]);
		expect(graph.edges.map((e) => e.id)).toEqual(['group:sources/shop-group:staging', 'group:staging-group:marts', 'group:marts-group:orders/fulfilment/staging']);
		expect(graph.nodes.map((n) => [n.data.count, n.data.ok, n.data.stale, n.data.failed])).toEqual([[2, 0, 0, 0], [2, 1, 1, 0], [2, 1, 0, 1], [1, 1, 0, 0]]);
	});

	it('draws an open folder as a box around its subfolders, with edges meeting the cards inside', () => {
		const graph = folderGraph(nodes, new Set(['staging']));
		expect(ids(graph)).toEqual([
			['group:sources/shop', null],
			['folder:staging', null],
			['group:staging/shop', 'folder:staging'],
			['group:staging/crm', 'folder:staging'],
			['group:marts', null],
			['group:orders/fulfilment/staging', null]
		]);
		expect(graph.nodes[1].data).toMatchObject({ folder: 'staging', label: 'staging', nodeCount: 2, stale: 1 });
		expect(graph.nodes[2].data.label).toBe('shop');
		expect(graph.edges.map((e) => e.id)).toContain('group:sources/shop-group:staging/crm');
		expect(graph.edges.some((e) => e.source === 'folder:staging' || e.target === 'folder:staging')).toBe(false);
	});

	it('nests open subfolders as boxes, with edges attached to the nodes inside', () => {
		const closed: string[] = [];
		const graph = folderGraph(nodes, new Set(['staging', 'staging/shop']), { onclose: (f) => closed.push(f) });
		expect(ids(graph).slice(1, 5)).toEqual([
			['folder:staging', null],
			['folder:staging/shop', 'folder:staging'],
			['model:stg_orders', 'folder:staging/shop'],
			['group:staging/crm', 'folder:staging']
		]);
		expect(graph.edges.map((e) => e.id)).toEqual(expect.arrayContaining(['group:sources/shop-model:stg_orders', 'model:stg_orders-group:marts']));
		(graph.nodes[2].data.ontoggle as (f: string) => void)('staging/shop');
		expect(closed).toEqual(['staging/shop']);
	});

	it('holds back an open that would draw more than the cap, keeping the opens granted before it', () => {
		const many = (folder: string, n: number) => Array.from({ length: n }, (_, i) => node(`model:${folder}_${i}`, `sql/models/${folder}/${folder}_${i}.sql`));
		const all = [...many('orders', 400), ...many('billing', 400), ...many('crm', 3)];
		const g = folderGraph(all, ['billing', 'orders', 'crm']);
		expect(g.fit).toMatchObject({ granted: new Set(['billing', 'crm']), held: ['orders'], fits: true });
		// What the fit counts is what is drawn: the three folders, billing's 400 and crm's 3.
		expect(g.nodes).toHaveLength(g.fit.count);
		expect(g.fit.count).toBe(3 + 400 + 3);
		expect(tooManyToDraw(g)).toBe(false);
	});

	it('holds the folders inside one it held back, so reopening that folder asks for it alone', () => {
		const subs = Array.from({ length: 50 }, (_, s) => Array.from({ length: 20 }, (_, i) => node(`model:a${s}_${i}`, `sql/models/a/s${s}/a${s}_${i}.sql`))).flat();
		const b = Array.from({ length: 560 }, (_, i) => node(`model:b_${i}`, `sql/models/b/b_${i}.sql`));
		const tree = folderTree([...subs, ...b]);
		// Expand all asks outermost first: b fits, a with its 50 subfolders doesn't, and nothing inside a is opened.
		const all = fitOpenFolders(tree, ['b', 'a', ...Array.from({ length: 50 }, (_, s) => `a/s${s}`)]);
		expect(all.granted).toEqual(new Set(['b']));
		expect(all.held).toHaveLength(51);
		// Asked for before a, its subfolder is held with it all the same.
		expect(fitOpenFolders(tree, ['a/s0', 'b', 'a']).held).toEqual(['a', 'a/s0']);
		// With b closed again, a opens: none of its subfolders is still asked for.
		expect(fitOpenFolders(tree, ['a'])).toMatchObject({ granted: new Set(['a']), held: [] });
	});

	it('draws the largest top-level folders and a card for the rest when they alone are over the cap', () => {
		// Asymmetric sizes, so a wrong order keeps the wrong folders: f000 holds 1 node, f649 holds 650.
		const all = Array.from({ length: 650 }, (_, i) => {
			const f = `f${String(i).padStart(3, '0')}`;
			return Array.from({ length: i + 1 }, (_, j) => node(`model:${f}_${j}`, `sql/models/${f}/${f}_${j}.sql`));
		}).flat();
		const g = folderGraph(all, []);
		expect(g.nodes).toHaveLength(MAX_DRAWN);
		expect(g.fit).toMatchObject({ more: 51, count: MAX_DRAWN, fits: true });
		const kept = g.nodes.filter((n) => n.type === 'folder').map((n) => n.id);
		expect(kept).toContain('group:f649');
		expect(kept).not.toContain('group:f050');
		expect(g.nodes.find((n) => n.id === MORE_ID)?.data.label).toBe('+51 more · Pick folders');
		for (const e of g.edges) expect(kept.includes(e.source) || e.source === MORE_ID).toBe(true);
		// Asked for explicitly, the same graph is not cut down: nothing fits.
		expect(folderGraph(all, [], { explicit: true }).fit).toMatchObject({ fits: false, count: 650 });
	});
});

describe('folder graph layout', () => {
	const within = (inner: { x: number; y: number; w: number; h: number }, outer: { w: number; h: number }) =>
		inner.x >= 0 && inner.y >= 0 && inner.x + inner.w <= outer.w && inner.y + inner.h <= outer.h;

	it('sizes each box around its contents, places them inside it, and keeps siblings apart', () => {
		const graph = folderGraph(nodes, new Set(['staging', 'staging/shop', 'staging/crm', 'marts']));
		const laid = layoutFolderGraph(graph.nodes, graph.edges);
		const byId = new Map(laid.map((n) => [n.id, n]));
		const box = (id: string) => ({ ...byId.get(id)!.position, w: byId.get(id)!.width!, h: byId.get(id)!.height! });
		const card = (id: string) => ({ ...byId.get(id)!.position, w: 236, h: 61 });
		expect(within(box('folder:staging/shop'), box('folder:staging'))).toBe(true);
		expect(within(box('folder:staging/crm'), box('folder:staging'))).toBe(true);
		expect(within(card('model:stg_orders'), box('folder:staging/shop'))).toBe(true);
		const [a, b] = [box('folder:staging/shop'), box('folder:staging/crm')];
		const overlap = a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
		expect(overlap).toBe(false);
		// Lineage orders the top-level boxes left to right.
		expect(box('folder:staging').x + box('folder:staging').w).toBeLessThanOrEqual(box('folder:marts').x);
	});
});

describe('opening a folder', () => {
	it('moves its siblings out of the way: no boxes or cards overlap at any level', () => {
		const many: CatalogNode[] = [];
		for (let f = 0; f < 14; f++)
			for (let i = 0; i < 5; i++) many.push(node(`model:f${f}_${i}`, `sql/models/marts/f${f}/sub${i % 2}/m${i}.sql`, i ? [`model:f${f}_0`] : f ? ['model:f0_0'] : []));
		const t = folderTree(many);
		const size = (n: Node) => ({ w: n.width ?? 236, h: n.height ?? 61 });
		for (const open of [['marts/f0'], ['marts/f3'], ['marts/f3', 'marts/f3/sub0'], ['marts/f13'], ['marts/f3', 'marts/f3/sub0', 'marts/f3/sub1']]) {
			const g = folderGraph(many, new Set(open), { tree: t, scope: ['marts'] });
			const placed = layoutFolderGraph(g.nodes, g.edges);
			const overlaps = [...Map.groupBy(placed, (n) => n.parentId ?? '').values()].flatMap((group) =>
				group.flatMap((a) =>
					group.filter((b) => {
						if (a.id >= b.id) return false;
						const [sa, sb] = [size(a), size(b)];
						return a.position.x < b.position.x + sb.w && b.position.x < a.position.x + sa.w && a.position.y < b.position.y + sb.h && b.position.y < a.position.y + sa.h;
					}).map((b) => `${a.id} × ${b.id}`)
				)
			);
			expect(overlaps, open.join(', ')).toEqual([]);
		}
	});
});

describe('a layout given nodes it cannot place', () => {
	const card = (id: string, parentId?: string): Node => ({ id, type: 'asset', position: { x: 0, y: 0 }, data: {}, ...(parentId ? { parentId } : {}) });
	it('names a node whose parent is not drawn, rather than leaving it at the origin', () => {
		expect(() => layoutFolderGraph([card('a'), card('b', 'folderbox:gone')], [])).toThrow('b is inside folderbox:gone, which is not drawn');
	});
	it('names an edge to a node it does not draw, rather than failing inside dagre', () => {
		expect(() => layoutFolderGraph([card('a'), card('b')], [{ id: 'a-c', source: 'a', target: 'c' }])).toThrow('a → c links c, which is not drawn');
	});
	it('names a node drawn before its parent', () => {
		expect(() => layoutFolderGraph([card('b', 'box'), { ...card('box'), type: 'folderBox' }], [])).toThrow('b is drawn before its parent box');
	});
});

describe('folders that read each other', () => {
	const m = (name: string, folder: string, upstream: string[] = []) => node(`model:${name}`, `sql/models/${folder}/${name}.sql`, upstream.map((u) => `model:${u}`));
	// orders/staging feeds billing/staging, which feeds orders/marts: orders and billing read each other.
	const tangled = [m('o_stg', 'orders/staging'), m('b_stg', 'billing/staging', ['o_stg']), m('o_mart', 'orders/marts', ['b_stg']), m('b_mart', 'billing/marts', ['o_mart'])];
	// The same tangle one level down, inside shop.
	const nested = [m('o_stg', 'shop/orders/staging'), m('b_stg', 'shop/billing/staging', ['o_stg']), m('o_mart', 'shop/orders/marts', ['b_stg']), m('b_mart', 'shop/billing/marts', ['o_mart'])];
	/** `n` folders in a ring: each folder's node reads the one before, and the first folder's second node reads the last. */
	const ring = (n: number) => {
		const names = Array.from({ length: n }, (_, i) => `r${i}`);
		return [...names.map((f, i) => m(`${f}_a`, f, i ? [`${names[i - 1]}_a`] : [])), m('r0_b', 'r0', [`${names[n - 1]}_a`])];
	};
	/** Each drawn node's position on the canvas, adding up the boxes around it. */
	const absolute = (laid: Node[]) => {
		const byId = new Map(laid.map((n) => [n.id, n]));
		return (id: string) => {
			let x = 0;
			for (let at = byId.get(id); at; at = at.parentId ? byId.get(at.parentId) : undefined) x += at.position.x;
			return x;
		};
	};
	const folderCards = (g: { nodes: Node[] }) => g.nodes.filter((n) => n.type === 'folder').map((n) => [n.id, n.parentId ?? null]);

	it('draws top-level folders that read each other as one card naming both, with no line between them', () => {
		const g = folderGraph(tangled, []);
		expect(g.open).toEqual(new Set());
		expect(folderCards(g)).toEqual([['group:loop:orders|billing', null]]);
		expect(g.nodes.find((n) => n.id === 'group:loop:orders|billing')?.data.label).toBe('orders · billing');
		expect(g.edges).toEqual([]);
	});

	it('draws folders that read each other inside an open folder as one card in its box', () => {
		const g = folderGraph(nested, ['shop']);
		expect(g.open).toEqual(new Set(['shop']));
		expect(folderCards(g)).toEqual([['group:loop:shop/orders|shop/billing', 'folder:shop']]);
	});

	it('opens the loop with one of its folders: both in its box, every line left to right but the dashed one that closes it', () => {
		const g = folderGraph(nested, ['shop', 'shop/orders', 'shop/billing']);
		const box = 'folder:loop:shop/orders|shop/billing';
		expect(g.nodes.find((n) => n.id === box)?.parentId).toBe('folder:shop');
		expect(g.nodes.filter((n) => n.parentId === box).map((n) => n.id).sort()).toEqual(['folder:shop/billing', 'folder:shop/orders']);
		const x = absolute(layoutFolderGraph(g.nodes, g.edges));
		const back = g.edges.filter((e) => e.data?.loop === 'back');
		// billing/staging feeds orders/marts against the loop's order: the one line drawn right to left.
		expect(back.map((e) => [e.source, e.target])).toEqual([['group:shop/billing/staging', 'group:shop/orders/marts']]);
		for (const e of back) expect([x(e.source) > x(e.target), e.style]).toEqual([true, expect.stringContaining('stroke-dasharray')]);
		for (const e of g.edges.filter((e) => !back.includes(e))) expect([e.id, x(e.source) < x(e.target), e.style]).toEqual([e.id, true, expect.not.stringContaining('stroke-dasharray')]);
	});

	it('keeps a node in a loop drawn: a loop holding a node card stays open, with no control to close it', () => {
		// m holds x beside its subfolder f: f's a reads x, and x reads f's b.
		const g = folderGraph([m('b', 'm/f'), m('x', 'm', ['b']), m('a', 'm/f', ['x']), m('y', 'm')], ['m']);
		const box = g.nodes.find((n) => n.id.startsWith('folder:loop:'));
		expect(box?.parentId).toBe('folder:m');
		expect(g.nodes.find((n) => n.id === 'model:x')?.parentId).toBe(box?.id);
		expect(g.nodes.some((n) => n.id.startsWith('group:loop:'))).toBe(false);
		expect(box?.data.ontoggle).toBeUndefined();
		expect(g.standIn('model:x')).toBe('model:x');
	});

	it('finds no loop through folders left out for room', () => {
		// Room for two folders and the "more" card: a and b are drawn; q, r and s are left out. a reads q and q
		// reads a; r and s read each other.
		const nodes = [
			...['a1', 'a3', 'a4', 'a5'].map((n) => m(n, 'a')), m('a2', 'a', ['q1']), m('q1', 'q', ['a1']),
			...['b1', 'b2', 'b3', 'b4'].map((n) => m(n, 'b')),
			m('r1', 'r'), m('s1', 's', ['r1']), m('r2', 'r', ['s1'])
		];
		const g = folderGraph(nodes, [], { reserve: MAX_DRAWN - 3 });
		expect(g.fit.more).toBe(3);
		expect(g.nodes.map((n) => n.id).sort()).toEqual(['group:a', 'group:b', MORE_ID]);
	});

	it('opens a loop of more than four folders at once, with no control to close it; one of four stays a card', () => {
		const onclose = () => {};
		expect(folderCards(folderGraph(ring(4), [], { onclose })).map(([id]) => id)).toEqual(['group:loop:r0|r1|r2|r3']);
		const g = folderGraph(ring(5), [], { onclose });
		expect(folderCards(g)).toEqual([['group:r0', 'folder:loop:r0|r1|r2|r3|r4'], ['group:r1', 'folder:loop:r0|r1|r2|r3|r4'], ['group:r2', 'folder:loop:r0|r1|r2|r3|r4'], ['group:r3', 'folder:loop:r0|r1|r2|r3|r4'], ['group:r4', 'folder:loop:r0|r1|r2|r3|r4']]);
		expect(g.nodes.find((n) => n.id === 'folder:loop:r0|r1|r2|r3|r4')?.data.ontoggle).toBeUndefined();
	});
});
