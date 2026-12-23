// A clone or janitor job's own plan, which the Plan page shows in place of a build's: frozen as its launch is, from
// the publication the job is from, and read from the live warehouse, so previewing it needs the job's own permission.

import type { JobDetail, LaunchVerb, PlanProgress, WorkPlan } from '$lib/api';
import type { OwnPlanPage } from '@sqlstack/dagnet-ui/plan-page/host';
import { app } from '$lib/state/app.svelte';

export function jobWorkPlan(page: OwnPlanPage<LaunchVerb, JobDetail, 'clone' | 'janitor'>) {
	const jobWork = $derived(page.kind);
	/** The permission previewing the job needs: its plan reads the live warehouse. */
	const workCapability = $derived(jobWork === 'clone' ? ('run.clone' as const) : jobWork === 'janitor' ? ('run.janitor' as const) : null);
	const workMissing = $derived(workCapability && !app.can(workCapability) ? workCapability : null);
	/** Options only a build job takes, typed on a clone or janitor job. */
	const workProblem = $derived(jobWork && page.rewrites ? `A ${jobWork} job has nothing to rebuild or reprocess.` : null);
	/** The command and the publication the job is from: launching freezes the job as published, so a republish plans it again. */
	const workKey = $derived(
		jobWork && page.jobRun && page.job.data ? JSON.stringify([page.jobRun.job, page.jobRun.narrowing.select, page.jobRun.narrowing.exclude, page.job.data.snapshotId]) : ''
	);
	let work = $state<{ key: string; plan: WorkPlan } | null>(null);
	let workError = $state<{ key: string; message: string; replacedBy?: string; cancelled?: boolean } | null>(null);
	let workPlanning = $state(false);
	/** The location's step while the job's plan waits, and how long ago it was asked for. */
	let workProgress = $state<PlanProgress | null>(null);
	let workFresh = false;
	let workSeq = 0;
	$effect(() => {
		const key = workKey;
		const scope = app.scope;
		const jobRun = page.jobRun;
		const narrowing = jobRun?.narrowing;
		// One plan at a time, as the location takes one per person: the next command plans once this one answers.
		if (!scope || !key || !jobRun || !narrowing || workMissing || workProblem || page.typing || workPlanning || work?.key === key || workError?.key === key) return;
		const mine = ++workSeq;
		const timer = setTimeout(async () => {
			workPlanning = true;
			const stop = new AbortController();
			const fresh = workFresh;
			workFresh = false;
			workProgress = null;
			try {
				const result = await app.client.planBuild(scope, [], {
					fresh,
					job: { jobKey: jobRun.job, select: narrowing.select, exclude: narrowing.exclude },
					onProgress: (progress) => mine === workSeq && (workProgress = progress),
					onRequest: (id) => page.waitFor(id, stop),
					signal: stop.signal
				});
				if (mine !== workSeq) return;
				if (result.work) work = { key, plan: result.work };
				else workError = { key, message: result.error ?? `The location sent no ${jobWork} plan`, replacedBy: result.replacedBy && page.newerCommand(result.replacedBy), cancelled: result.cancelled };
			} catch (e) {
				if (mine === workSeq && !stop.signal.aborted) workError = { key, message: e instanceof Error ? e.message : String(e) };
			} finally {
				page.waited(stop);
				workPlanning = false;
				workProgress = null;
			}
		}, 400);
		return () => clearTimeout(timer);
	});
	const workShown = $derived(work?.key === workKey ? work.plan : null);
	function replanWork() {
		workFresh = true;
		work = null;
		workError = null;
	}

	return {
		get problem() {
			return workProblem;
		},
		get ready() {
			return workShown !== null || workMissing !== null;
		},
		get shown() {
			return workShown !== null;
		},
		get planning() {
			return workPlanning;
		},
		get progress() {
			return workProgress;
		},
		get error() {
			return workError?.key === workKey ? workError : null;
		},
		again() {
			workError = null;
		},
		/** The plan on screen; null until it arrives. */
		get plan() {
			return workShown;
		},
		/** The permission the person lacks to preview the job. */
		get missing() {
			return workMissing;
		},
		/** The command and publication the plan is of. */
		get key() {
			return workKey;
		},
		replan: replanWork
	};
}
