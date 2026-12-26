import { describe, expect, it } from 'vitest';
import type { CatalogNode, Run, RunNode } from '$lib/api';
import { groupTiming, nodesTimes, timingLines } from '@sqlstack/dagnet-ui/run-tree/run-timing';
import { runTree, timesOf, type TreeRow } from './run-tree';
import { withViewFields } from '$lib/build-area/status-fixtures';

const T0 = Date.UTC(2026, 11, 6, 1, 0);
const sec = (s: number) => new Date(T0 + s * 1000).toISOString();
const node = (name: string, status: RunNode['status'], start: number | null, end: number | null = null, runId = 'r') =>
	({ runId, nodeKey: `model:${name}`, status, startedAt: start === null ? null : sec(start), endedAt: end === null ? null : sec(end) }) as unknown as RunNode;
const whole: [number, number] = [T0 - 3_600_000, T0 + 10 * 3_600_000];

describe('groupTiming', () => {
	it('gives a folder of two views run 20 minutes apart its 20 min elapsed, two segments, and its 2.5 s of work in its tooltip', () => {
		const times = nodesTimes([node('view_a', 'success', 0, 1.5), node('view_b', 'success', 1200, 1201)]);
		const t = groupTiming(times, T0 + 2_000_000, whole, 1);
		expect(t.work).toBe(2500);
		expect(t.span).toBe(1_201_000);
		expect(t.segments).toEqual([
			[T0, T0 + 1500],
			[T0 + 1_200_000, T0 + 1_201_000]
		]);
		expect(timingLines(t, T0)).toEqual(['Elapsed 20m 01s · node work 2.5s', 'ran 0:00 → 20:01']);
	});
});

describe('timesOf', () => {
	it("sums a nested folder's work over every node under it, and a job's equally whether its rows were read or not", () => {
		const nodes = Array.from({ length: 60 }, (_, i) => node(`m${i}`, 'success', i * 30, i * 30 + 1 + (i % 3)));
		const catalog = new Map(nodes.map((n, i) => [n.nodeKey, withViewFields({ key: n.nodeKey, kind: 'table', path: `sql/models/${i % 2 ? 'a/deep' : 'b'}/m${i}.sql`, group: null } as unknown as CatalogNode)]));
		const members = [{ id: 'r', jobKey: 'job', status: 'success' } as unknown as Run];
		const expected = nodes.reduce((sum, n) => sum + Date.parse(n.endedAt!) - Date.parse(n.startedAt!), 0);
		// Never read: the job's rows are not built.
		expect(timesOf(runTree(members, nodes, catalog)[0]).work).toBe(expected);
		const listing = new Map(catalog);
		const job = runTree(members, nodes, listing)[0];
		const sum = (row: TreeRow): number => (row.node ? timesOf(row).work : row.children.reduce((n, c) => n + sum(c), 0));
		expect(sum(job)).toBe(expected);
		for (const folder of job.children) expect(timesOf(folder).work).toBe(sum(folder));
		// Read once, the job's rows are built, and it sums them.
		expect(timesOf(runTree(members, nodes, listing)[0]).work).toBe(expected);
	});
});
