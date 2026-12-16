import { describe, expect, it } from 'vitest';
import type { GroupPlanMember, JobGroupMember, PlanDocument } from '$lib/api';
import { memberFailureReason, memberRelations, planStages, plannedWaits } from './group-plan';

const planned = (job: string, stage: number): GroupPlanMember => ({ job, stage, plan: {} as PlanDocument, error: null });
const failed = (job: string, stage: number): GroupPlanMember => ({ job, stage, plan: null, error: 'S027: two warehouses' });

describe('a group plan', () => {
	it('groups members by stage in the order the server lists them', () => {
		expect(planStages([planned('load', 0), planned('orders', 0), planned('marts', 1), planned('exports', 2)]).map((s) => [s.stage, s.members.map((m) => m.job)])).toEqual([
			[0, ['load', 'orders']],
			[1, ['marts']],
			[2, ['exports']]
		]);
	});

	it.each([
		{ members: [planned('load', 0)], expected: null },
		{ members: [planned('load', 0), failed('marts', 1)], expected: "marts couldn't be planned. Fix it and plan again." },
		{ members: [failed('load', 0), failed('marts', 1)], expected: "load and marts couldn't be planned. Fix them and plan again." },
		{ members: [failed('load', 0), failed('marts', 1), failed('exports', 2)], expected: "load and 2 other jobs couldn't be planned. Fix them and plan again." }
	])('says Run waits on the members that failed, naming them: $expected', ({ members, expected }) => {
		expect(memberFailureReason(members)).toBe(expected);
	});

	it("lights the members a member waits for and those waiting for it, through others, and not those sharing an upstream with it", () => {
		const member = (jobKey: string, stage: number, ups: string[]): JobGroupMember => ({
			jobKey,
			stage,
			upstream: ups.map((u) => ({ jobKey: u, source: 'lineage' })),
			reasons: ups.map((u) => ({ upstreamJob: u, fromNode: `model:${u}_out`, toNode: `model:${jobKey}_in` }))
		});
		// load → orders → marts → exports, and refunds waits on load beside orders; audit stands alone.
		const group = [member('load', 0, []), member('audit', 0, []), member('orders', 1, ['load']), member('refunds', 1, ['load']), member('marts', 2, ['orders', 'load']), member('exports', 3, ['marts'])];
		expect(Object.fromEntries(memberRelations('orders', group))).toEqual({
			load: { side: 'up', why: 'orders_in reads load_out' },
			marts: { side: 'down', why: 'marts_in reads orders_out' },
			exports: { side: 'down', why: null }
		});
	});

	it("reads the group's waits from the plan only when every member reports them", () => {
		const waits = { waitsFor: ['load'], notWaitedFor: ['audit'], reasons: [], notBefore: { time: '23:00', timezone: 'Europe/London' }, startBy: null };
		expect(plannedWaits([{ ...planned('load', 0) }, { ...planned('marts', 1), waits }])).toBeNull();
		expect(plannedWaits([{ ...planned('load', 0), waits: { ...waits, waitsFor: [], notWaitedFor: [], notBefore: null } }, { ...planned('marts', 1), waits }])).toEqual([
			{ jobKey: 'load', stage: 0, upstream: [], waitsFor: [], notWaitedFor: [], reasons: [], notBefore: null, startBy: null },
			{ jobKey: 'marts', stage: 1, upstream: [{ jobKey: 'load', source: null }], ...waits }
		]);
	});
});
