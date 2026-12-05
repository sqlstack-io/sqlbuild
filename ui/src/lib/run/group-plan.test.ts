import { describe, expect, it } from 'vitest';
import type { GroupPlanMember, PlanDocument } from '$lib/api';
import { memberFailureReason, planStages } from './group-plan';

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
});
