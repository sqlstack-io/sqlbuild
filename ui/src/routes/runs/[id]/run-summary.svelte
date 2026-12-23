<script lang="ts">
	import { latestAttempts } from './utils';
	import type { RowState } from './utils/run-tree';
	import { groupedCount } from '$lib/format/plural';
	import { COLOUR, JOB_LOUD, jobFigures, pick as pickOf, type Fig } from '@sqlstack/dagnet-ui/run-head/figures';
	import Summary from '@sqlstack/dagnet-ui/run-head/run-summary.svelte';
	import type { RunDetailState } from './state.svelte';
	import { actionFilter, DONE_ACTIONS, QUICK, type QuickFilter } from './utils/log-query';
	import { memberOutcomes } from './utils/job-outcomes';

	// What SQLBuild counts on the summary line under a run's title: a group's jobs by outcome, and its nodes as
	// failed, audits failed, warnings, running, skipped, not run, waiting, and built or what a clone or janitor did.
	// Each node figure writes its words into the log's filter and takes them out again; it reads as pressed
	// whenever the filter holds them.
	let { view }: { view: RunDetailState } = $props();

	const s = $derived(view.summary);
	const members = $derived(view.detail?.children ?? []);
	/** Jobs, not attempts: a retried job counts once. */
	const jobTotal = $derived(latestAttempts(members).length);
	const live = $derived(view.active);
	const quiet = $derived(members.length > 0);
	const n = (x: number) => groupedCount(x);

	const pick = (figs: Fig[], loud: string[], done: string | string[]) => pickOf(figs, loud, done, quiet, live);

	const outcomes = $derived(memberOutcomes(members, view.queued));
	/** Ready jobs that retry a failed attempt, beside the ready count. */
	const readyRetries = $derived([...(view.queued?.values() ?? [])].filter((q) => !q.upstream && !q.notBefore && q.retry).length);
	/** Jobs holding a worker now, told on the running figure's hover; the location's worker limit isn't reported. */
	const workers = $derived(live ? latestAttempts(members).filter((r) => r.status === 'running' || r.status === 'launched' || r.status === 'unresponsive').length : null);
	const allJobFigs = $derived(jobFigures(outcomes, readyRetries, workers, view.jobFilter, (outcome) => (view.jobFilter = outcome)));
	const jobFigs = $derived(pick(allJobFigs, JOB_LOUD, 'succeeded'));

	/** The tree state each node figure narrows the run's tree to as well. */
	const TREE: Record<string, RowState> = { failed: 'failed', running: 'running', skipped: 'skipped', not_run: 'not_run', waiting: 'waiting', built: 'built' };
	const nodeFig = (key: string, count: number, word: string, filter: QuickFilter, tone: Fig['tone'], colour: string, note?: string): Fig => {
		const on = view.logHolds(filter.text);
		return {
			key,
			n: count,
			word,
			tone,
			colour,
			note,
			on,
			toggle: () => {
				view.toggleLog(filter.text);
				if (TREE[key]) view.treeFilter = on ? null : TREE[key];
			},
			title: on ? `Take ${filter.text} out of the log filter` : `Filter the log: ${filter.text}`
		};
	};
	/** A clone or janitor run says what it did to its nodes (copied, view recreated, archived…), never that it built them. */
	const acts = $derived(view.run?.work.command === 'clone' || view.run?.work.command === 'janitor');
	const doneFigs = $derived(
		acts
			? DONE_ACTIONS.filter((a) => s.actions.has(a)).map((a) => {
					const f = actionFilter(a);
					return nodeFig(`action:${a}`, s.actions.get(a)!, f.label, f, undefined, COLOUR.ok);
				})
			: [nodeFig('built', s.built, 'built', QUICK.built, undefined, COLOUR.ok, s.incremental ? `${s.incremental} incremental, +${n(s.incrementalRows)} rows` : undefined)]
	);
	const allNodeFigs = $derived([
			nodeFig('failed', s.failed, 'failed', QUICK.failed, 'err', COLOUR.err),
			nodeFig('checks_failed', s.checksFailed, s.checksFailed === 1 ? 'audit failed' : 'audits failed', QUICK.auditsFailed, 'err', COLOUR.none),
			// A clone's warnings (missing in origin, origin input older) have no done action, so they fill the bar themselves.
			nodeFig('warned', s.warned, s.warned === 1 ? 'warning' : 'warnings', QUICK.warnings, 'warn', acts ? COLOUR.warn : COLOUR.none),
			nodeFig('running', s.running, 'running', QUICK.running, 'run', COLOUR.run),
			nodeFig('skipped', s.skipped, 'skipped', QUICK.skipped, 'muted', COLOUR.muted),
			nodeFig('not_run', s.notRun, 'not run', QUICK.notRun, 'muted', COLOUR.muted),
			nodeFig('checks_not_run', s.checksNotRun, s.checksNotRun === 1 ? 'audit not run' : 'audits not run', QUICK.auditsNotRun, 'muted', COLOUR.none),
			nodeFig('waiting', s.waiting, 'waiting', QUICK.waiting, 'muted', COLOUR.none),
			...doneFigs
	]);
	const nodeFigs = $derived(pick(allNodeFigs, ['failed', 'checks_failed', 'warned', 'not_run', 'running'], doneFigs.map((f) => f.key)));

	const nodeTotal = $derived(view.countedNodes.length);
</script>

<Summary jobs={members.length ? { total: jobTotal, figs: jobFigs, bar: allJobFigs } : null} nodes={{ total: nodeTotal, figs: nodeFigs, bar: allNodeFigs }} {live} />
