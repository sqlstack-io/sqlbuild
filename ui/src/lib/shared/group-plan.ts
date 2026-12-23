// A job group's plan, one plan per member job: its stages, what couldn't be planned, and how the members wait for
// each other. Pure; no side effects.

import { directWaits, memberReach, type JobGroupMember } from './group-waits';

/** What a planned group member waits for and why, and its time settings; absent from a server that doesn't report them. */
export type GroupPlanWaits = Pick<JobGroupMember, 'reasons' | 'startBy' | 'notBefore' | 'notWaitedFor'> & { waitsFor: string[] };

/**
 * One member job of a group's plan: its stage in the group's order (0 for a member that waits for no other, else one
 * more than the latest stage it waits for), and its plan, as the product plans a job, or why it couldn't be planned.
 */
export type GroupPlanMember<P> = { job: string; stage: number; waits?: GroupPlanWaits } & ({ plan: P; error: null } | { plan: null; error: string });

type Member = GroupPlanMember<unknown>;

/** A group plan's members by stage, in the group's order: stage 0 first, its members by job as the server lists them. */
export function planStages<M extends Member>(members: readonly M[]): { stage: number; members: M[] }[] {
	const stages: { stage: number; members: M[] }[] = [];
	for (const member of members) {
		const last = stages.at(-1);
		if (last?.stage === member.stage) last.members.push(member);
		else stages.push({ stage: member.stage, members: [member] });
	}
	return stages;
}

/** Why Run waits on a group plan's members that couldn't be planned, naming them; null when every member was planned. */
export function memberFailureReason(members: readonly Member[]): string | null {
	const failure = memberFailure(members);
	return failure && `${failure.named.join(' and ')}${failure.rest} couldn't be planned. ${failure.fix}`;
}

/** The members a group plan couldn't plan, as its failure line names them: up to two by name, more as a count after the first. */
export function memberFailure(members: readonly Member[]): { named: string[]; rest: string; fix: string } | null {
	const failed = members.filter((m) => m.error).map((m) => m.job);
	if (!failed.length) return null;
	const fix = `Fix ${failed.length === 1 ? 'it' : 'them'} and plan again.`;
	return failed.length <= 2 ? { named: failed, rest: '', fix } : { named: [failed[0]], rest: ` and ${failed.length - 1} other jobs`, fix };
}

/** A stage's jobs and the nodes their plans will run, for its header; members that couldn't be planned add no nodes. */
export function stageTotals<M extends Member>(members: readonly M[], willRun: (member: M) => number | null): { jobs: number; toRun: number } {
	return { jobs: members.length, toRun: members.reduce((sum, m) => sum + (willRun(m) ?? 0), 0) };
}

/** How each other member relates to `focus`: one it waits for, directly or through others, or one waiting for it, with the nodes behind a direct wait. */
export type MemberRelation = { side: 'up' | 'down'; why: string | null };

/** The members `focus` waits for and those waiting for it, as the group's declaration orders them. */
export function memberRelations(focus: string, members: readonly JobGroupMember[]): Map<string, MemberRelation> {
	const reach = memberReach(members);
	const byKey = new Map(members.map((m) => [m.jobKey, m]));
	const why = (downstream: string, upstream: string) => {
		const reason = byKey.get(downstream)?.reasons.find((r) => r.upstreamJob === upstream);
		return reason ? `${shortKey(reason.toNode)} reads ${shortKey(reason.fromNode)}` : null;
	};
	const related = new Map<string, MemberRelation>();
	for (const up of reach.up.get(focus) ?? []) related.set(up, { side: 'up', why: why(focus, up) });
	for (const down of reach.down.get(focus) ?? []) related.set(down, { side: 'down', why: why(down, focus) });
	return related;
}

const shortKey = (key: string) => key.slice(key.indexOf(':') + 1);

/** A member card's tooltip: its full name, then the members it waits for directly, each with the nodes behind the wait. */
export function memberTitle(job: string, members: readonly JobGroupMember[] | null): string {
	if (!members) return job;
	const waits = directWaits(members).direct.get(job) ?? [];
	const reasons = members.find((m) => m.jobKey === job)?.reasons ?? [];
	const lines = waits.slice(0, 4).map((up) => {
		const reason = reasons.find((r) => r.upstreamJob === up);
		return `Waits for ${up}${reason ? `: ${shortKey(reason.toNode)} reads ${shortKey(reason.fromNode)}` : ''}`;
	});
	if (waits.length > 4) lines.push(`and ${waits.length - 4} more`);
	const excluded = members.find((m) => m.jobKey === job)?.notWaitedFor ?? [];
	if (excluded.length) lines.push(`Not waited for (by design): ${excluded.join(', ')}`);
	return [job, ...lines].join('\n');
}

/**
 * What a run started here does with a member's `not_before`: a run a person starts ignores it, so the member starts
 * once the jobs it waits for are done; null for a member without one.
 */
export function memberTimeNote(job: string, members: readonly JobGroupMember[] | null): string | null {
	const notBefore = members?.find((m) => m.jobKey === job)?.notBefore;
	return notBefore ? `Normally waits until ${notBefore.time} ${notBefore.timezone}; running now` : null;
}

/**
 * A group plan's members as the group's waits read them, from the plan when it reports them (as an ad-hoc group's
 * does), else null: the page then reads them from the group's job.
 */
export function plannedWaits(members: readonly Member[]): JobGroupMember[] | null {
	if (!members.length || !members.every((m) => m.waits)) return null;
	return members.map((m) => ({ jobKey: m.job, stage: m.stage, upstream: m.waits!.waitsFor.map((jobKey) => ({ jobKey, source: null })), ...m.waits! }));
}
