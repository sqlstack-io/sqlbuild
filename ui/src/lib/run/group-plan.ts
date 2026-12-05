import type { GroupPlanMember } from '$lib/api';
import { willRunCount } from './cant-run';
import { migrationSteps } from './plan-steps';
import { planSectionCounts, planTotals } from './plan-totals';

/** A group plan's members by stage, in the group's order: stage 0 first, its members by job as the server lists them. */
export function planStages(members: readonly GroupPlanMember[]): { stage: number; members: GroupPlanMember[] }[] {
	const stages: { stage: number; members: GroupPlanMember[] }[] = [];
	for (const member of members) {
		const last = stages.at(-1);
		if (last?.stage === member.stage) last.members.push(member);
		else stages.push({ stage: member.stage, members: [member] });
	}
	return stages;
}

/** The nodes a member's plan will run, as its plan's index heads them. */
export function memberWillRun(member: GroupPlanMember): number | null {
	if (!member.plan) return null;
	return willRunCount(planTotals(planSectionCounts(member.plan), migrationSteps(member.plan)).run, member.plan.cant_run ?? []);
}

/** Why Run waits on a group plan's members that couldn't be planned, naming them; null when every member was planned. */
export function memberFailureReason(members: readonly GroupPlanMember[]): string | null {
	const failed = members.filter((m) => m.error).map((m) => m.job);
	if (!failed.length) return null;
	const named = failed.length === 1 ? failed[0] : failed.length === 2 ? `${failed[0]} and ${failed[1]}` : `${failed[0]} and ${failed.length - 1} other jobs`;
	return `${named} couldn't be planned. Fix ${failed.length === 1 ? 'it' : 'them'} and plan again.`;
}
