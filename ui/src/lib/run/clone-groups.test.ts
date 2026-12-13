import { describe, expect, it } from 'vitest';
import { cloneRows, cloneTree, NO_SCHEMA, schemaOf } from './clone-groups';
import type { PlannedNode } from '$lib/api';

const node = (name: string, destination: string | null, origin: string | null = destination, action = 'copy'): PlannedNode => ({ node: `model:${name}`, action, origin, destination });
const FOLDERS: Record<string, string> = { 'model:orders': 'shop/staging', 'model:orders_daily': 'shop/marts', 'model:payments': 'shop/staging', 'model:fx': '' };
const plan = [
	node('payments', 'UAT."ANALYTICS".PAYMENTS', 'PROD.ANALYTICS.PAYMENTS'),
	node('orders_daily', 'UAT.MARTS.ORDERS_DAILY', null, 'recreate_view'),
	node('orders', 'UAT.ANALYTICS.ORDERS'),
	node('fx', 'UAT.ANALYTICS.FX'),
	node('rates', 'rates', null)
];

describe('clone plan groups', () => {
	it('reads the schema before the name, unquoted, and none from a bare name', () => {
		expect(schemaOf('DB."Sales".ORDERS')).toBe('Sales');
		expect(schemaOf('analytics.orders')).toBe('analytics');
		expect(schemaOf('orders')).toBeNull();
		expect(schemaOf('DB."my.schema".ORDERS')).toBe('my.schema');
		expect(schemaOf('DB.SALES."a.b"')).toBe('SALES');
		expect(schemaOf('`cat`.`sales`.`orders`')).toBe('sales');
		expect(schemaOf('`proj.dataset.orders`')).toBe('dataset');
		expect(schemaOf('`dataset.orders`')).toBe('dataset');
		expect(schemaOf(null)).toBeNull();
	});

	it('nests folders inside the schema each node is copied into, counting every node beneath', () => {
		const tree = cloneTree(plan, (key) => FOLDERS[key] ?? '');
		expect(tree.map((g) => [g.name, g.total])).toEqual([['ANALYTICS', 3], ['MARTS', 1], [NO_SCHEMA, 1]]);
		const analytics = tree[0];
		expect(analytics.nodes.map((n) => n.node)).toEqual(['model:fx']);
		expect(analytics.groups.map((g) => [g.name, g.total])).toEqual([['shop', 2]]);
		expect(analytics.groups[0].groups[0].nodes.map((n) => n.node)).toEqual(['model:orders', 'model:payments']);
		expect([...tree[1].actions]).toEqual([['recreate_view', 1]]);
	});

	it('keeps a node with no origin relation in its destination schema', () => {
		const tree = cloneTree(plan, (key) => FOLDERS[key] ?? '');
		const marts = cloneRows(tree, 'all').filter((r) => r.kind === 'node').map((r) => r.kind === 'node' && r.node.node);
		expect(marts).toContain('model:orders_daily');
		expect(marts).toContain('model:rates');
	});

	it('lists only open groups, each open group its subfolders before its own nodes', () => {
		const tree = cloneTree(plan, (key) => FOLDERS[key] ?? '');
		const label = (r: ReturnType<typeof cloneRows>[number]) => (r.kind === 'group' ? r.group.name : r.node.node);
		expect(cloneRows(tree, new Set()).map(label)).toEqual(['ANALYTICS', 'MARTS', NO_SCHEMA]);
		expect(cloneRows(tree, new Set(['s:ANALYTICS'])).map(label)).toEqual(['ANALYTICS', 'shop', 'model:fx', 'MARTS', NO_SCHEMA]);
	});
});
