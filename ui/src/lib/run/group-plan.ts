import type { GroupPlanMember } from '$lib/api';
import { stageTotals as stageTotalsOf } from '@sqlstack/dagnet-ui/group-plan';
import { willRunCount } from './cant-run';
import { migrationSteps } from './plan-steps';
import { planSectionCounts, planTotals } from './plan-totals';

export { memberFailure, memberFailureReason, memberRelations, memberTimeNote, memberTitle, plannedWaits, planStages, type MemberRelation } from '@sqlstack/dagnet-ui/group-plan';

/** The nodes a member's plan will run, as its plan's index heads them. */
export function memberWillRun(member: GroupPlanMember): number | null {
	if (!member.plan) return null;
	return willRunCount(planTotals(planSectionCounts(member.plan), migrationSteps(member.plan)).run, member.plan.cant_run ?? []);
}

/** A stage's jobs and the nodes their plans will run, for its header; members that couldn't be planned add no nodes. */
export const stageTotals = (members: readonly GroupPlanMember[]) => stageTotalsOf(members, memberWillRun);
