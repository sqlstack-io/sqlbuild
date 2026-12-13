import { describe, expect, it } from 'vitest';
import type { ChangeOp, NodeChange, SnapshotChange } from '$lib/api';
import { nodeChangeGroups, nodeChangeLine, summarizeChange } from './changes';

const change = (key: string, op: ChangeOp = 'added'): NodeChange => ({ key, kind: null, op, formerKey: null, compiledOnly: false, codeOnly: false, detail: '', columns: [] });
const many = (n: number, prefix: string, op: ChangeOp = 'added') => Array.from({ length: n }, (_, i) => change(`${prefix}:n${i}`, op));

describe('node change summaries', () => {
	it('counts a first deploy by change and kind, largest first, in plain nouns', () => {
		const nodes = [...many(3, 'model'), ...many(1200, 'audit'), change('udf:margin'), ...many(2, 'model', 'removed'), change('widget:x')];
		expect(nodeChangeGroups(nodes)).toEqual([
			{ op: 'added', prefix: 'audit', count: 1200, noun: 'audits' },
			{ op: 'added', prefix: 'model', count: 3, noun: 'models' },
			{ op: 'removed', prefix: 'model', count: 2, noun: 'models' },
			{ op: 'added', prefix: 'udf', count: 1, noun: 'function' },
			{ op: 'added', prefix: 'widget', count: 1, noun: 'widget' }
		]);
		expect(nodeChangeLine(nodes)).toBe('added 1,200 audits · added 3 models · removed 2 models · 2 more kinds');
	});

	it('keeps SQL and Python hooks apart, so each kind is its own group', () => {
		expect(nodeChangeGroups([change('sql_hook:a'), change('hook:b')]).map((g) => [g.prefix, g.noun])).toEqual([
			['hook', 'Python hook'],
			['sql_hook', 'SQL hook']
		]);
	});

	it('names the nodes when there are only a few', () => {
		expect(nodeChangeLine([change('model:orders', 'changed'), change('seed:carriers')])).toBe('changed model:orders · added seed:carriers');
		expect(nodeChangeLine([])).toBe('No node changes');
	});
});

describe('deploy summaries', () => {
	const deploy = (nodes: NodeChange[], modules: SnapshotChange['modules']) => ({ nodes, modules, orchestration: [], roles: [], environment: null }) as unknown as SnapshotChange;
	const code = (key: string): NodeChange => ({ ...change(key, 'changed'), codeOnly: true });

	it('counts code-only node changes and their modules apart from definition changes', () => {
		const modules = [{ path: 'python/consts.py', op: 'changed' as const }, { path: 'python/rates.py', op: 'added' as const }];
		expect(summarizeChange(deploy([code('asset:a'), code('check:b'), change('model:c', 'changed')], modules))).toBe('1 node · code changed in 2 nodes (2 modules)');
	});

	it('never calls a deploy whose only change is code a deploy without changes', () => {
		expect(summarizeChange(deploy([code('asset:a')], [{ path: 'python/consts.py', op: 'changed' }]))).toBe('code changed in 1 node (1 module)');
		expect(summarizeChange(deploy([], []))).toBe('No definition changes');
	});
});
