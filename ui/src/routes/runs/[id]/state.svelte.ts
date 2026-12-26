import { goto } from '$app/navigation';
import { to } from '$lib/paths';
import { followRun, followedStatements, newFollow, type RunFollow } from './api/follow';
import { app } from '$lib/state/app.svelte';
import { createResource } from '$lib/state/resource.svelte';
import { afterPaint } from '@sqlstack/dagnet-ui/paint';
import { noteLaunched } from '@sqlstack/dagnet-ui/launches.svelte';
import { rerunBuildCommand, selectionRerun } from './utils/selection-rerun';
import { commandJob, selectionHref } from '$lib/run/command';
import { runCostOf, runFailures, summaryOf, type RunFailure } from './utils';
import { checkTally } from './utils/summary';
import type { BottomTab } from './types';
import { runState, type FollowedPart } from '@sqlstack/dagnet-ui/run-page/state.svelte';
import { DEMO, type Run, type RunCommand, type RunDetail, type RunEvent, type RunNode } from '$lib/api';
import { errorMessage } from '$lib/platform/labels';
import { createSelection } from '@sqlstack/dagnet-ui/selection/state.svelte';
import { ASKED } from './utils/banners';

/** What the page follows of a run: the shared page's part, and the run's statements. */
type Followed = Pick<RunFollow, 'events' | 'lines' | 'logs'> & { id: string; statements: ReturnType<typeof followedStatements>; failed?: FollowedPart[] };

/** Run detail state: the run page's own, with SQLBuild's statements, cost, checks, failures and rerun commands. */
export function createRunDetailState(runId: string) {
	// Each run's events, output and statements carry on from where the last read stopped, in one request at a
	// time, and a run read once after it ended is not read again: its record cannot change.
	/** Whether the page reads the runs' printed output: it can quote warehouse data, so it needs view.evidence. */
	const printing = () => app.client.supports('listRunOutput') && app.can('view.evidence');
	const follows = new Map<string, RunFollow>();
	/** A run's follow in the page's location: another location may let the person see its output, or not. */
	const followOf = (id: string) => {
		const key = `${app.scope?.locationId}|${id}`;
		return follows.get(key) ?? follows.set(key, newFollow(printing())).get(key)!;
	};
	// The page remembers each read's last answer so Back shows it at once, by its place among the page's reads: dagnet-ui
	// wraps every read in the same retrying function, so a read's text no longer tells them apart.
	let reads = 0;
	const core = runState<Run, RunNode, RunDetail, RunCommand, RunEvent, Followed, ReturnType<typeof createSelection>, BottomTab>(
		{
			app,
			resource: (load, topics, options) => createResource(load, topics, { ...options, read: `run page read ${reads++}` }),
			selection: (initial) => createSelection({ initial }),
			open: (path) => goto(to(path)),
			// A group's job runs are builds.
			workOf: (run) => run?.work.command ?? 'build',
			errorMessage,
			noErrorText: DEMO ? 'not recorded in this demo' : 'you may not view node error text here',
			asked: ASKED
		},
		runId,
		async (id, ended) => {
			const follow = followOf(id);
			await followRun(app.client, app.scope!, follow, { id, ended });
			const failed = follow.failedOutput === null ? undefined : [{ part: 'output', message: follow.failedOutput }];
			return { id, events: follow.events, lines: follow.lines, logs: follow.logs, statements: followedStatements(follow), failed };
		}
	);

	/** The runs' check results, tallied as their events are read on. */
	const tallyChecks = checkTally();
	const checks = $derived(tallyChecks(core.runLogs));
	/** Each run's statements in start order, numbered from 1, run by run as the page shows them. */
	const statements = $derived((core.followRes.data ?? []).flatMap((r) => r.statements));
	// A run's cost arrives only with a warehouse sync, not as the run moves; a group run's lists its job runs' too.
	const costRes = createResource((client, scope) => (client.supports('listRunCost') ? afterPaint().then(() => client.listRunCost(scope, runId)) : Promise.resolve([])), ['warehouse_sync'], { every: 3000 });
	const cost = $derived(costRes.data ? runCostOf(costRes.data) : null);

	// A failed audit's warehouse error: its result's evidence read, audited like a node's error, once per result.
	const auditErrorsReadable = $derived(app.client.supports('getCheckEvidence') && app.can('view.evidence'));
	let auditErrors = $state<Record<string, string | null>>({});
	const auditsAsked = new Set<string>();
	async function loadAuditError(eventId: string, bindingKey: string | null) {
		if (!auditErrorsReadable || !bindingKey || auditsAsked.has(eventId) || !app.scope) return;
		auditsAsked.add(eventId);
		try {
			auditErrors[eventId] = (await app.client.getCheckEvidence(app.scope, bindingKey, eventId)).executionError;
		} catch {
			auditErrors[eventId] = null;
		}
	}
	/** Reads a failure's error text, once, when it is shown. */
	function loadFailureText(f: RunFailure) {
		if (f.kind === 'check') return void loadAuditError(f.id, f.checkId);
		const n = core.nodes.find((x) => `${x.runId}/${x.nodeKey}` === f.id);
		if (n) void core.loadNodeError(n);
	}
	/** What made the run fail, with the error text read so far (behind view.evidence); the summary, the menu and the banners share it. */
	const failures = $derived(runFailures(core.currentNodes, checks.failures, statements, core.run?.target ?? '', { node: core.nodeErrorText, audit: (eventId) => auditErrors[eventId] ?? null }));

	/** The statement a check's "In Statements" opened. */
	let statementFocus = $state<string | null>(null);

	const summary = $derived(summaryOf(core.countedNodes, checks, core.active));
	/** Plan these: the plan page for the selection, as the job (or the group) would build it. */
	const planLink = $derived(
		core.selection.select.trim()
			? selectionHref(core.selection, { job: core.run?.kind === 'job_group' ? undefined : (core.run?.jobKey ?? undefined) })
			: null
	);

	/**
	 * Reruns the selection, or the nodes `picked` names, kept within this run, alone or with what depends on it, and
	 * opens the new run; a refusal is thrown for the dialog to show. A group launches again, linked as this run's rerun;
	 * any other run starts a build within it, which the server keeps a run of this run's job, linked the same way.
	 */
	async function rerunSelection(downstream: boolean, picked: { select: string; exclude: string } = core.selection) {
		const run = core.run;
		if (!run) return;
		await startRerun(run.kind === 'job_group' && run.jobKey ? run.jobKey : null, selectionRerun(picked, run.id, downstream), run.command);
	}

	/**
	 * Starts the plain build `sqb build --select <select> --exclude <exclude>` straight away, as the Plan page's Run starts
	 * that command, and opens the new run as `runId`, so a second press after a lost answer can't start a second run; a
	 * refusal is thrown for the dialog to show. A command naming a job group is a run of the group filtered to the rest
	 * of its selection; any other is a build with this run's flags. The menu starts only a run that repeats no flag
	 * beyond its job's settings this way; one that does is reviewed on the Plan page first.
	 */
	async function rerunCommand(select: string[], exclude: string[], runId: string) {
		const named = commandJob({ verb: 'build', select, exclude, flags: {} });
		await startRerun(named?.job ?? null, named ? { select: named.narrowing.select, exclude: named.narrowing.exclude } : { select, exclude }, core.run?.command ?? null, runId);
	}

	/** Launches `job` narrowed to `words`, or with no job a build of them with the flags `command` carries, and opens the new run. */
	async function startRerun(job: string | null, words: { select: string[]; exclude: string[] }, command: readonly string[] | null, runId?: string) {
		const scope = app.scope;
		if (!scope || !core.run) return;
		const started = job ? await app.client.launchJob(scope, job, { ...words, runId }) : await app.client.launchAdhocRun(scope, { command: rerunBuildCommand(words, command), priority: 0 }, runId);
		noteLaunched(started.id);
		await goto(to(`/runs/${started.id}`));
	}

	const own = {
		costRes,
		get cost() {
			return cost;
		},
		get statements() {
			return statements;
		},
		/** What made the run fail, failed audits and nodes, with the error text read so far. */
		get failures() {
			return failures;
		},
		loadFailureText,
		get statementFocus() {
			return statementFocus;
		},
		/** A check's query: the Statements tab, filtered to its node, with that statement open. */
		showStatement(statementId: string, nodeKey: string) {
			core.focusNode(nodeKey, 'statements');
			statementFocus = statementId;
		},
		get summary() {
			return summary;
		},
		get planLink() {
			return planLink;
		},
		get tab(): BottomTab {
			return core.tab;
		},
		set tab(value: BottomTab) {
			if (value !== 'statements') statementFocus = null;
			core.tab = value;
		},
		rerunSelection,
		rerunCommand
	};
	// The core's members are copied as they are defined, getters included: a spread would read each once, here.
	return Object.defineProperties({}, { ...Object.getOwnPropertyDescriptors(core), ...Object.getOwnPropertyDescriptors(own) }) as Omit<typeof core, keyof typeof own> & typeof own;
}

export type RunDetailState = ReturnType<typeof createRunDetailState>;
