import { describe, expect, it } from 'vitest';
import type { Run, RunNode } from '$lib/api';
import { attemptLabel, baseVersion, currentNodes, memberVersionTag, spanVersions, retriedMembers } from './members';

const member = (id: string, jobKey: string, memberAttempt: number | null, rerunOfRunId: string | null = null) =>
	({ id, jobKey, memberAttempt, rerunOfRunId, parentRunId: 'group' }) as unknown as Run;

describe('member attempts of a group run', () => {
	const first = member('first', 'partner_export_job', null);
	const second = member('second', 'partner_export_job', 2, 'first');
	const orders = member('orders', 'orders_job', null);

	it('counts each retried member job once', () => {
		expect(retriedMembers([first, second, orders])).toBe(1);
		expect(retriedMembers([first, orders])).toBe(0);
	});

	it('labels the attempts of a retried member and leaves other members unlabelled', () => {
		const siblings = [first, second, orders];
		expect(attemptLabel(first, siblings)).toBe('attempt 1 · retried');
		expect(attemptLabel(second, siblings)).toBe('attempt 2');
		expect(attemptLabel(orders, siblings)).toBeNull();
	});
});

describe('the versions of a group run', () => {
	const run = (snapshotGeneration: number | null, startedAt: string | null = '2026-11-29T02:00:00Z') => ({ snapshotGeneration, startedAt }) as unknown as Run;

	const group = (generation: number, more: Partial<Run> = {}) => ({ snapshotGeneration: generation, versionPolicy: 'newest', skippedVersions: [], ...more }) as unknown as Run;

	it('spans the versions started members ran on, oldest first, and leaves out members that never started', () => {
		expect(spanVersions(group(41), [run(42), run(41), run(42), run(43, null)], null)).toEqual([41, 42]);
	});

	it('adds a newer version the next jobs will take, unless the run passed over it or is pinned', () => {
		// No job has started on v42 yet: the run is already going from v41 to it.
		expect(spanVersions(group(41), [run(41), run(41, null)], 42)).toEqual([41, 42]);
		// Before any job starts, the run's own version is where it starts from.
		expect(spanVersions(group(41), [run(41, null)], 42)).toEqual([41, 42]);
		expect(spanVersions(group(41, { skippedVersions: [{ generation: 42 }] } as Partial<Run>), [run(41)], 42)).toEqual([]);
		expect(spanVersions(group(41, { versionPolicy: 'pinned' }), [run(41)], 42)).toEqual([]);
		// Every job started on v42, the newest: nothing changed while the run went.
		expect(spanVersions(group(41), [run(42), run(42)], 42)).toEqual([]);
	});

	it('names none when every started member ran on one version, or a version was pruned', () => {
		expect(spanVersions(group(42), [run(42), run(42), run(41, null)], null)).toEqual([]);
		expect(spanVersions(group(42), [run(42), run(null)], null)).toEqual([]);
	});

	it("starts a group's jobs from the oldest version one started on, or the run's own until one starts", () => {
		// Queued on v41, every job started on v42 once it was published.
		expect(baseVersion(group(41), [run(42), run(43), run(41, null)])).toBe(42);
		expect(baseVersion(group(41), [run(42, null)])).toBe(41);
		expect(baseVersion(null, [])).toBeNull();
	});

	it('tags a member only when its version differs from the one its group started from', () => {
		expect(memberVersionTag(run(42), 41)).toBe('v42');
		expect(memberVersionTag(run(41), 41)).toBeNull();
		expect(memberVersionTag(run(null), 41)).toBeNull();
		expect(memberVersionTag(run(42), null)).toBeNull();
		expect(memberVersionTag(run(42, null), 41)).toBeNull();
	});
});
