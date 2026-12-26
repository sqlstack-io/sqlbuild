// A deep job group with long job names, for the group Plan page's layout test: twelve stages, one of
// twenty members, each member named like a generated job (35 characters and more) and declared in nested
// folders, and one member the location couldn't plan (`?mock&deepgroup=clean` plans every member, so it
// runs). Turned on with `?mock&deepgroup`; plan it with
// `sqb build --select job_group:deep_nightly_job_group`. Pure apart from wrapping the client it is given.

import type { ApiClient } from '../client';
import type { GroupPlanMember, Job, JobDetail, JobGroupMember, PlanResult, WaitReason } from '../types';
import { newRequestId } from '$lib/browser/request-id';
import { BIG_GROUP } from '@sqlstack/dagnet-ui/lineage/fixtures/big-group';

export const DEEP_GROUP = 'deep_nightly_job_group';

/** Members per stage: one wide stage of twenty, the rest narrow. */
const SIZES = [3, 20, 4, 4, 3, 3, 2, 2, 2, 2, 1, 1];
const AREAS = ['orders', 'customers', 'inventory', 'payments', 'shipping', 'returns', 'pricing', 'suppliers', 'regions', 'finance', 'marketing', 'support'];
const STEPS = ['daily_totals', 'latest_snapshot', 'history_rollup', 'enriched_events', 'curated_facts'];
/** The mock catalog's nodes, which each member's card opens onto. */
const NODES = ['raw__orders', 'stg_orders', 'fact_orders', 'hourly_order_activity', 'daily_activity_rollup', 'activity_report'];
/** The member whose plan fails. */
const BROKEN = (stages: string[][]) => stages[4][1];

type Shape = { stages: string[][]; members: JobGroupMember[] };

function deepShape(): Shape {
	const stages = SIZES.map((size, s) => Array.from({ length: size }, (_, i) => `${AREAS[s]}_${STEPS[i % STEPS.length]}_${i + 1}_incremental_refresh_job`));
	const members = stages.flatMap((stage, s) =>
		stage.map((jobKey, i): JobGroupMember => {
			const before = stages[s - 1] ?? [];
			const ups = before.length ? [...new Set([before[i % before.length], before[(i + 1) % before.length]])] : [];
			const node = NODES[s % NODES.length];
			const reasons: WaitReason[] = ups.map((up) => ({ upstreamJob: up, fromNode: `model:${NODES[(s - 1) % NODES.length]}`, toNode: `model:${node}` }));
			// The last stage's member is held until a time of day in scheduled runs.
			const notBefore = s === stages.length - 1 ? { time: '23:00', timezone: 'Europe/London' } : null;
			return { jobKey, stage: s, upstream: ups.map((u) => ({ jobKey: u, source: 'lineage' as const })), reasons, notBefore };
		})
	);
	return { stages, members };
}

/** Where a member is declared: a folder per area, nested under the stage's layer. */
const fileOf = (stage: number, jobKey: string) => `jobs/nightly/${stage < 4 ? 'early' : 'late'}/${AREAS[stage]}/${jobKey}.py`;

const usesGroup = (command: readonly string[]) => command.some((t) => t.includes(`job_group:${DEEP_GROUP}`));
const asBigGroup = (command: readonly string[]) => command.map((t) => t.replaceAll(`job_group:${DEEP_GROUP}`, `job_group:${BIG_GROUP}`));

export function deepGroup(client: ApiClient, { clean = false } = {}): ApiClient {
	const shape = deepShape();
	const stageOf = new Map(shape.members.map((m) => [m.jobKey, m.stage]));
	const memberJob = (template: JobDetail, jobKey: string, i: number): JobDetail => {
		const nodes = [`model:${NODES[(stageOf.get(jobKey) ?? 0) % NODES.length]}`];
		return { ...template, key: jobKey, kind: 'job', description: `Refreshes ${jobKey.split('_')[0]} step ${i + 1}`, select: nodes[0].slice(6), members: null, nodes, nodeCount: nodes.length, resolvedNodes: nodes, sourceFile: fileOf(stageOf.get(jobKey) ?? 0, jobKey), groupMembers: null, memberOf: [DEEP_GROUP], triggerIds: [], lastRun: null };
	};
	return new Proxy(client, {
		get(target, prop, receiver) {
			const value = Reflect.get(target, prop, receiver);
			if (prop === 'checkAdhocRun')
				return async (...[scope, request]: Parameters<ApiClient['checkAdhocRun']>) => target.checkAdhocRun(scope, usesGroup(request.command) ? { ...request, command: asBigGroup(request.command) } : request);
			if (prop === 'launchJob')
				return async (...[scope, key, options]: Parameters<ApiClient['launchJob']>) => target.launchJob(scope, key === DEEP_GROUP ? BIG_GROUP : key, options);
			if (prop === 'getJob')
				return async (...[scope, key]: Parameters<ApiClient['getJob']>): Promise<JobDetail | null> => {
					if (key !== DEEP_GROUP && !stageOf.has(key)) return target.getJob(scope, key);
					const template = (await target.getJob(scope, BIG_GROUP))!;
					if (key !== DEEP_GROUP) return memberJob(template, key, shape.members.findIndex((m) => m.jobKey === key));
					const nodes = [...new Set(NODES.map((n) => `model:${n}`))];
					return { ...template, key, description: 'Every nightly refresh, in twelve stages', members: shape.members.map((m) => m.jobKey), nodes, nodeCount: nodes.length, resolvedNodes: nodes, groupMembers: shape.members, triggerIds: [], lastRun: null };
				};
			if (prop === 'listJobs')
				return async (...[scope]: Parameters<ApiClient['listJobs']>): Promise<Job[]> => {
					const [jobs, template] = await Promise.all([target.listJobs(scope), target.getJob(scope, BIG_GROUP)]);
					return [...jobs, ...shape.members.map((m, i) => memberJob(template!, m.jobKey, i))];
				};
			if (prop === 'planBuild')
				return async (...[scope, command, options]: Parameters<ApiClient['planBuild']>): Promise<PlanResult> => {
					if (!usesGroup(command)) return target.planBuild(scope, command, options);
					const result = await target.planBuild(scope, asBigGroup(command), options);
					if (!result.plan) return result;
					const template = result.plan;
					const broken = clean ? null : BROKEN(shape.stages);
					const members: GroupPlanMember[] = shape.members.map((m, i) => {
						if (m.jobKey === broken) return { job: m.jobKey, stage: m.stage, plan: null, error: `P001: SQL syntax error in model ${NODES[m.stage % NODES.length]}\n  help: check the expression after WHERE` };
						// Each member runs its own number of models, 1 to 37.
						const count = ((i * 7) % 37) + 1;
						const models = Array.from({ length: count }, (_, k) => ({ ...template.models[k % template.models.length], name: `model:${m.jobKey.split('_')[0]}_part_${k + 1}` }));
						return { job: m.jobKey, stage: m.stage, plan: { ...template, selected_count: count, models }, error: null };
					});
					return { plan: null, members, error: null, requestId: newRequestId(), answeredSeconds: 12.4 };
				};
			return typeof value === 'function' ? value.bind(target) : value;
		}
	});
}
