import { describe, expect, it } from 'vitest';
import type { Run } from '$lib/api';
import { attemptLabel, memberVersions, memberVersionTag, retriedMembers, versionsText } from './members';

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

	it('names the versions started members ran on, oldest first, and leaves out members that never started', () => {
		expect(memberVersions([run(42), run(41), run(42), run(43, null)])).toEqual([41, 42]);
		expect(versionsText([41, 42])).toBe('v41 and v42');
		expect(versionsText([41, 42, 43])).toBe('v41, v42 and v43');
	});

	it('names none when every started member ran on one version, or a version was pruned', () => {
		expect(memberVersions([run(42), run(42), run(41, null)])).toEqual([]);
		expect(memberVersions([run(42), run(null)])).toEqual([]);
	});

	it("tags a member only when its version differs from its group's", () => {
		const group = run(41);
		expect(memberVersionTag(run(42), group)).toBe('v42');
		expect(memberVersionTag(run(41), group)).toBeNull();
		expect(memberVersionTag(run(null), group)).toBeNull();
		expect(memberVersionTag(run(42), null)).toBeNull();
		expect(memberVersionTag(run(42, null), group)).toBeNull();
	});
});
