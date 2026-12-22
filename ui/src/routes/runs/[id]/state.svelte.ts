import { goto } from '$app/navigation';
import { to } from '$lib/paths';
import { DEMO, type MemberRetryScope, type RunEdge, type RunEvent, type RunNode, type RunNodeError } from '$lib/api';
import { untrack } from 'svelte';
import { followRun, followedStatements, newFollow, type RunFollow } from './api/follow';
import { errorMessage } from '$lib/platform/labels';
import { app } from '$lib/state/app.svelte';
import { createResource } from '$lib/state/resource.svelte';
import { afterPaint } from '$lib/browser/paint';
import { createSelection } from '$lib/state/selection.svelte';
import { rerunBuildCommand, selectionRerun } from './utils/selection-rerun';
import { nodeLabel } from '$lib/operate/labels';
import { commandJob, selectionHref } from '$lib/run/command';
import { pageMemory } from './utils/page-memory';
import { runFailures, summaryOf, withNameToggled, type RunFailure } from './utils';
import { checkTally } from './utils/summary';
import { holdsText, QUICK, toggleText } from './utils/log-query';
import { isActiveRun } from '$lib/status';
import { formatStamp } from '@sqlstack/ui-kit/time';
import type { BottomTab } from './types';
import { bannersFor } from '$lib/shared/run-head/banners';
import { ASKED } from './utils/banners';
import { currentNodes, groupNodeRows, groupNodes, latestAttempts, previousAttempt, progressOf, queuedJobs, runCostOf, spanVersions, baseVersion } from './utils';
import type { RowState } from './utils/run-tree';
import type { RunLog } from './utils/events';
import { TimeMerge } from './utils/time-list';
import { groupRetryRows, restartableJobs } from './utils/group-retry-rows';

function message(error: unknown): string {
	return error instanceof Error ? error.message : String(error);
}

const NO_EDGES: RunEdge[] = [];

/** Run detail state: data, the node selection that filters the bottom pane, and actions. */
export function createRunDetailState(runId: string) {
	// Back to this page restores it as it was.
	const memory = pageMemory(runId);
	const remembered = <T>(key: string, fallback: T): T => (key in memory ? (memory[key] as T) : fallback);
	// A running job run changes many times a second. Its node states are small and reload at most every
	// second; its log, statements, output and cost at most every few seconds, so the page keeps up
	// instead of falling ever further behind.
	const BULKY = { every: 3000 };
	// `runs` too: a job run or rerun of this run is queued as a run of its own.
	// Raw: each reload replaces the detail whole, and a node unchanged since the last read keeps its object, so
	// the work cached per node object is reused instead of every node coming back as a new proxy.
	const detailRes = createResource((client, scope) => client.getRunDetail(scope, runId), (): string[] => ['runs', ...runTopics()], { every: 1000, raw: true });
	// The page shows without the lineage, read once the nodes are and again when their count moves; skip causes and
	// ready nodes wait for it. A signal asks again, which costs nothing while the count holds and retries a failed read.
	const nodeCount = $derived(detailRes.data?.nodes.length ?? null);
	// The reads below start after the page they arrive for has painted: started in the task that draws it, they
	// hold its first paint back, and on a large group run there is one for each job run.
	const edgesRes = createResource(
		async (client, scope) => {
			const count = nodeCount;
			if (count === null) return null;
			await afterPaint();
			return { nodeCount: count, edges: await client.getRunEdges(scope, runId, count) };
		},
		(): string[] => ['runs', ...runTopics()],
		{ raw: true }
	);
	// Derived, so a reload that brings the same lineage back leaves what reads it alone.
	const edges = $derived(edgesRes.data?.edges ?? NO_EDGES);
	const edgesKnown = $derived(!edgesRes.error && edgesRes.data?.nodeCount === nodeCount);
	// A group run's own reads are nearly empty, so its log and statements gather its job runs' too.
	// A string of the sorted IDs, so the reads below reload only when the set of runs changes: not on every detail
	// reload, nor when a reload lists the job runs in another order, which would read every one again at once.
	const runKey = $derived([runId, ...(detailRes.data?.children ?? []).map((c) => c.id).sort()].join(','));
	/** The runs of `key` as the page shows them: the run, then its job runs in the detail's order, read without following it. */
	const inOrder = (key: string): string[] => {
		const order = [runId, ...untrack(() => (detailRes.data?.children ?? []).map((c) => c.id))];
		const rank = (id: string) => {
			const i = order.indexOf(id);
			return i < 0 ? order.length : i;
		};
		return key.split(',').sort((a, b) => rank(a) - rank(b));
	};
	/** Each of the page's runs changes under its own topic: the bulky reads follow those, not the location's runs. */
	const runTopics = (): string[] => runKey.split(',').map((id) => `run:${id}`);
	// How many signals each run had, and how many of each other kind, such as `all` (a reconnect, which may
	// have missed any) and `warehouse_sync` (which brings cost): a read is repeated only when its count moved.
	const signalled = new Map<string, number>();
	$effect(() =>
		app.client.changes.subscribe(({ channel }) => {
			const key = channel.startsWith('run:') ? channel.slice(4) : channel.split(':')[0];
			signalled.set(key, (signalled.get(key) ?? 0) + 1);
		})
	);
	/**
	 * Reads `read` for each of the page's runs, again only for a run with signals on `topics(id)` since this reading
	 * last read it: a group run's page reads the job runs that moved, not every member on every change.
	 */
	function perRun<T>(read: (id: string) => Promise<T[]>, topics: (id: string) => string[] = (id) => [id]) {
		const held = new Map<string, { seen: string; rows: T[] }>();
		/** The runs the last answer covered: before a group's detail loads, only the group run itself. */
		let answered = $state<string | null>(null);
		const readAll = async (): Promise<T[]> => {
			const asked = runKey;
			const parts = inOrder(asked).map(async (id) => {
				const seen = ['all', ...topics(id)].map((key) => signalled.get(key) ?? 0).join('/');
				const key = `${app.scope?.locationId}|${id}`;
				// Asked again once the page has painted: a read under way when this one began may have answered meanwhile.
				if (held.get(key)?.seen !== seen) await afterPaint();
				const kept = held.get(key);
				if (kept?.seen === seen) return kept.rows;
				const rows = await read(id);
				held.set(key, { seen, rows });
				return rows;
			});
			const rows = (await Promise.all(parts)).flat();
			// Only an answer for the runs followed now can make the read whole; an older one finishing late cannot undo it.
			if (asked === runKey) answered = asked;
			return rows;
		};
		return {
			read: readAll,
			/** Whether the last answer covers every run the page follows, so a count of it is the whole count. */
			get whole() {
				return !!detailRes.data && answered === runKey;
			}
		};
	}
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
	/** The runs whose events and output were complete when a read started: ended, by the detail last read. */
	const endedRuns = () => {
		const d = untrack(() => detailRes.data);
		return new Set([d?.run, ...(d?.children ?? [])].filter((r) => r && !isActiveRun(r.status)).map((r) => r!.id));
	};
	/** What each run's last read found; a run's lists change only with its own next read, so an unread run keeps its part. */
	const followed = perRun(async (id) => {
		const follow = followOf(id);
		await followRun(app.client, app.scope!, follow, { id, ended: endedRuns().has(id) });
		return [{ id, events: follow.events, lines: follow.lines, logs: follow.logs, statements: followedStatements(follow) }];
	});
	const followRes = createResource((client) => (client.supports('followRun') ? followed.read() : Promise.resolve([])), runTopics, { ...BULKY, raw: true });
	// Each run's lists only grow between reads: the merged lists take in what was added, not sort everything again.
	const eventsInTime = new TimeMerge<RunEvent>((e) => e.occurredAt);
	const outputInTime = new TimeMerge<RunFollow['lines'][number]>((l) => l.at);
	/** The runs' events with the lines their nodes logged with `ctx.log`, in time order. */
	const events = $derived(eventsInTime.merge((followRes.data ?? []).flatMap((r) => [[`${r.id} events`, r.events], [`${r.id} logs`, r.logs]] as const)));
	/** The runs' printed lines in time order; none where the person may not view evidence. */
	const output = $derived(outputInTime.merge((followRes.data ?? []).map((r) => [r.id, r.lines] as const)));
	/** Each run's log as read so far, the run first and then its job runs, for the log's parts. */
	/** What this run does to its nodes; a group's job runs are builds. */
	const work = $derived(detailRes.data?.run.work.command ?? 'build');
	/** Why each run failed outside any node, from the run and its job runs the page reads, for its log's failed command line. */
	const failureById = $derived(new Map([...(detailRes.data?.children ?? []), ...(detailRes.data ? [detailRes.data.run] : [])].map((r) => [r.id, r.failure])));
	const runLogs = $derived<RunLog[]>((followRes.data ?? []).map((r) => ({ id: r.id, events: r.events, logs: r.logs, output: r.lines, work: r.id === runId ? work : 'build', failure: failureById.get(r.id) ?? null })));
	/** The runs' check results, tallied as their events are read on. */
	const tallyChecks = checkTally();
	const checks = $derived(tallyChecks(runLogs));
	/** Each run's statements in start order, numbered from 1, run by run as the page shows them. */
	const statements = $derived((followRes.data ?? []).flatMap((r) => r.statements));
	// A run's cost arrives only with a warehouse sync, not as the run moves; a group run's lists its job runs' too.
	const costRes = createResource((client, scope) => (client.supports('listRunCost') ? afterPaint().then(() => client.listRunCost(scope, runId)) : Promise.resolve([])), ['warehouse_sync'], BULKY);

	const detail = $derived(detailRes.data ?? null);
	const run = $derived(detail?.run ?? null);
	// The versions a group run has gone through, when more than one, and when each was published: read only for
	// such a run, and again only when its versions change.
	const startedFrom = $derived(baseVersion(run, detail?.children ?? []));
	const versions = $derived(spanVersions(run, detail?.children ?? [], run && isActiveRun(run.status) ? (app.snapshot?.generation ?? null) : null));
	/** The newest version the run or any of its started jobs is on, whether or not its jobs differ. */
	const newestStarted = $derived(Math.max(run?.snapshotGeneration ?? 0, ...(detail?.children ?? []).flatMap((c) => (c.startedAt && c.snapshotGeneration !== null ? [c.snapshotGeneration] : []))));
	/**
	 * When each version from the group run's first to the newest was published, newest first, as many as that span.
	 * Read from the run and its job runs as the detail's own run read lists them, before their nodes and the reads
	 * that follow, so the versions a run took are marked as soon as it opens: for a live run, which may take the
	 * newest at any moment, and for an ended one with a job started on another version or a version passed over.
	 */
	const familyRes = createResource((client, scope) => afterPaint().then(() => client.getRunFamily(scope, runId)));
	const spanLimit = $derived.by(() => {
		const family = familyRes.data;
		const first = family?.run.kind === 'job_group' ? family.run.snapshotGeneration : null;
		const newest = app.snapshot?.generation ?? null;
		if (!family || first === null || newest === null || newest <= first) return 0;
		const moved = family.children.some((c) => c.startedAt && c.snapshotGeneration !== null && c.snapshotGeneration !== first);
		const spans = isActiveRun(family.run.status) || family.run.skippedVersions.length > 0 || moved;
		return spans ? Math.min(100, newest - first + 1) : 0;
	});
	const publishedRes = createResource(
		(client, scope) => {
			const limit = spanLimit;
			return limit ? afterPaint().then(() => client.listPublications(scope, { limit })) : Promise.resolve([]);
		},
		['snapshot']
	);
	const published = $derived(new Map((publishedRes.data ?? []).map((c) => [c.generation, c])));
	const nodes = $derived(detail?.nodes ?? []);
	/** A group run's nodes as they stand: each job's once, at its newest attempt; the tree and the counts read these. */
	const current = $derived(currentNodes(detail?.children ?? [], nodes));
	/** A group run's nodes counted once each, as the runs list counts them: the header's figures read these. */
	const counted = $derived(detail?.children.length ? groupNodeRows(detail.children, current) : current);
	const active = $derived(!!run && isActiveRun(run.status));
	// The location's queue, read only while a job of this run is queued: what each waits on and its place.
	const anyQueued = $derived(!!detail?.children.some((c) => c.status === 'queued'));
	const queueRes = createResource((client, scope) => (anyQueued && client.supports('listQueue') ? client.listQueue(scope) : Promise.resolve(null)), ['runs'], { ...BULKY, raw: true });
	const queued = $derived(anyQueued ? queuedJobs(detail?.children ?? [], nodes, queueRes.data ?? null) : null);
	const progress = $derived(progressOf(counted));
	const nodeGroups = $derived(groupNodes(nodes, active));
	/** The timeline shows every node: quick filters narrow the log, through its filter text, and nothing else. */
	const shownNodes = $derived(nodes);
	// ---- the log's one filter: the text in its box ----
	// The header's figures, the Errors chip and the Pick chips only add their words to it or take them out;
	// what is shown, what is pressed and the "Showing …" line are read back from it.
	let logQuery = $state<string>(remembered('logQuery', ''));
	/** A header figure narrows the run's tree, and a group run's graph, to one state, as well as the log. */
	let treeFilter = $state<RowState | null>(remembered('treeFilter', null));
	/** On a group run, the member job whose detail is open above the log. */
	let memberRun = $state<string | null>(remembered('memberRun', null));
	/** Each job's latest attempt, by job, so an open job and a refusal follow a retry. */
	const latestByJob = $derived(new Map(latestAttempts(detail?.children ?? []).map((c) => [c.jobKey ?? c.id, c.id])));
	/** A retried job's attempt before its latest, by the latest's run ID, for its row to say and link to. */
	const previousAttempts = $derived.by(() => {
		const children = detail?.children ?? [];
		return new Map(latestAttempts(children).flatMap((c) => (c.memberAttempt ? [[c.id, previousAttempt(children, c)] as const] : [])));
	});
	const jobOfRun = (id: string) => (detail?.children ?? []).find((c) => c.id === id)?.jobKey ?? id;
	/** The open job's latest attempt: a retry queued while it is open takes its place. */
	const openMember = $derived(memberRun ? (latestByJob.get(jobOfRun(memberRun)) ?? memberRun) : null);
	/** Session option: a header job count narrows a group run's tree to the jobs with that outcome. */
	let jobFilter = $state<string | null>(remembered('jobFilter', null));
	const cause = $derived(output.find((l) => l.error)?.text ?? null);
	/** What made the run fail, with the error text read so far (behind view.evidence); the summary, the menu and the banners share it. */
	const failures = $derived(
		runFailures(current, checks.failures, statements, run?.target ?? '', {
			node: (n) => {
				const read = nodeErrors[`${n.runId}/${n.nodeKey}`];
				return read && 'nodeKey' in read ? read.message : null;
			},
			audit: (eventId) => auditErrors[eventId] ?? null
		})
	);
	const banners = $derived(
		detail
			? bannersFor(detail, app.now, cause, ASKED)
			: []
	);
	const cost = $derived(costRes.data ? runCostOf(costRes.data) : null);
	let showDetails = $state(false);

	// ---- the selection to plan: the Lineage page's own selection, typed or picked ----
	// It reads like `sqb build -s …`; quick picks fill it, and ticking a node on the timeline or graph adds
	// or removes its name. The timeline, the graph and (by default) the log follow what it selects.
	const selection = createSelection({ initial: { select: remembered('select', ''), exclude: remembered('exclude', '') } });
	/** The run's nodes the selection selects, by key. */
	const selected = $derived(selection.keys ? [...new Set(nodes.filter((n) => selection.keys!.has(n.nodeKey)).map((n) => n.nodeKey))] : []);
	let tab = $state<BottomTab>(remembered('tab', 'log'));
	/** The run's nodes the selection leaves out by name (`--exclude`), struck through on the timeline and graph. */
	const excluded = $derived.by(() => {
		const out = new Set(selection.exclude.split(/\s+/).filter(Boolean));
		return nodes.filter((n) => out.has(nodeLabel(n.nodeKey))).map((n) => n.nodeKey);
	});

	/**
	 * Ticking a node always toggles whether it is shown: its plain name comes out of, or goes
	 * into, the selection; a node selected through a pick such as `fct_order_margin+` is excluded instead,
	 * and ticking it again takes the exclude back out.
	 */
	function selectNode(key: string) {
		tick([nodeLabel(key)], selected.includes(key));
	}
	/**
	 * A tree row's tick box does the same with the row's selector words (`job:x`, `path:<dir>` or node
	 * names): `covered` says every node under the row is selected already.
	 */
	function tick(selector: readonly string[], covered: boolean) {
		const has = (text: string, word: string) => text.split(/\s+/).includes(word);
		const set = (text: string, on: boolean) => selector.reduce((t, w) => (has(t, w) === on ? t : withNameToggled(t, w)), text);
		if (selector.every((w) => has(selection.exclude, w))) selection.exclude = set(selection.exclude, false);
		else if (selector.every((w) => has(selection.select, w))) selection.select = set(selection.select, false);
		else if (!covered) {
			// An exclude outranks a select, so words left in the exclude would keep the row half ticked.
			selection.exclude = set(selection.exclude, false);
			selection.select = set(selection.select, true);
		} else selection.exclude = set(selection.exclude, true);
	}

	/** A quick filter's click: its words go into the log's filter text, or come out again; the log shows. */
	function toggleLog(text: string) {
		logQuery = toggleText(logQuery, text);
		tab = 'log';
	}
	function clearSelection() {
		selection.select = '';
		selection.exclude = '';
	}

	// ---- Statements and Cost: a node picked for one of them; the log has its filter text instead ----
	// A jump's filter belongs to the tab it opened (`tab`); leaving that tab drops it.
	let focus = $state<{ label: string; keys: string[]; tab?: BottomTab; job?: string } | null>(remembered('focus', null));

	/** The failure summary's Show in log: its words become the log's filter text. */
	function showInLog(query: string) {
		logQuery = `${query} `;
		tab = 'log';
	}

	/**
	 * A node opened in the drawer (or none): the log narrows to it with `node:<name>` in its filter text, in
	 * place of the node it narrowed to before, and closing the drawer takes the word back out.
	 */
	function openDrawer(key: string | null) {
		const words = logQuery.split(/\s+/).filter((w) => w && !(drawer && w === `node:${nodeLabel(drawer)}`));
		if (key) words.push(`node:${nodeLabel(key)}`);
		logQuery = words.length ? `${[...new Set(words)].join(' ')} ` : '';
		drawer = key;
		if (key) showDetails = false;
		codeLine = null;
	}

	/**
	 * A node picked for a tab: the log gets `node:<name>` in its text; Statements and Cost follow it as before. With
	 * `job`, only that job's node, for a group run whose jobs build the same node key.
	 */
	function focusNode(key: string, nextTab: BottomTab, job?: string | null) {
		if (nextTab === 'log') {
			logQuery = toggleText(logQuery.split(/\s+/).filter((w) => w && !w.toLowerCase().startsWith('node:')).join(' '), `node:${nodeLabel(key)}`);
			focus = null;
		} else focus = job ? { label: `${nodeLabel(key)} in ${job}`, keys: [key], tab: nextTab, job } : { label: nodeLabel(key), keys: [key], tab: nextTab };
		tab = nextTab;
	}

	/** A group run's job: its detail opens above the log, which gets `job:<name>`, and statements and cost follow its nodes. Again closes it. */
	function openJob(runId: string, jobKey: string, keys: string[]) {
		const closing = openMember === runId;
		memberRun = closing ? null : runId;
		// The job takes the right-hand panel: a node or Details open there gives way.
		if (!closing) {
			if (drawer) openDrawer(null);
			showDetails = false;
		}
		const others = logQuery.split(/\s+/).filter((w) => w && !w.toLowerCase().startsWith('job:'));
		const next = closing ? others : [...others, `job:${jobKey}`];
		logQuery = next.length ? `${next.join(' ')} ` : '';
		focus = closing ? null : { label: jobKey, keys, job: jobKey };
	}

	function switchTab(next: BottomTab) {
		if (focus?.tab && focus.tab !== next) focus = null;
		if (next !== 'statements') statementFocus = null;
		tab = next;
	}

	// ---- failed nodes' error text ----
	// An audited evidence read: once per node, and only for errors shown, so a row read once is never read again.
	const errorsReadable = $derived(app.client.supports('getRunNodeErrors') && app.can('view.evidence'));
	let nodeErrors = $state<Record<string, RunNodeError | { failure: string }>>({});
	const errorsAsked = new Set<string>();
	/** The most nodes one read asks for, as the server allows. */
	const ERRORS_PER_READ = 100;
	/** Failed nodes asked for since the last read went out: rows drawn in one frame are read together. */
	let pendingErrors: RunNode[] = [];
	let errorsFlush: Promise<void> | null = null;
	/** Reads the errors and warnings of these nodes not read yet, after the next paint, up to 100 a request; each node's outcome is its own. */
	function loadNodeErrors(shown: readonly RunNode[]): Promise<void> {
		for (const n of shown) {
			const k = `${n.runId}/${n.nodeKey}`;
			const failed = n.status === 'failed' && !n.errorDetail;
			if ((!failed && !n.warningCount) || errorsAsked.has(k)) continue;
			errorsAsked.add(k);
			pendingErrors.push(n);
		}
		if (!pendingErrors.length) return Promise.resolve();
		return (errorsFlush ??= afterPaint().then(readPendingErrors));
	}
	async function readPendingErrors() {
		const asking = pendingErrors;
		pendingErrors = [];
		errorsFlush = null;
		const scope = app.scope;
		if (!errorsReadable || !scope) {
			for (const n of asking) nodeErrors[`${n.runId}/${n.nodeKey}`] = { failure: DEMO ? 'not recorded in this demo' : 'you may not view node error text here' };
			return;
		}
		const batches: RunNode[][] = [];
		for (let i = 0; i < asking.length; i += ERRORS_PER_READ) batches.push(asking.slice(i, i + ERRORS_PER_READ));
		await Promise.all(
			batches.map(async (batch) => {
				try {
					for (const read of await app.client.getRunNodeErrors(scope, batch)) {
						nodeErrors[`${read.runId}/${read.nodeKey}`] = read.error ?? { failure: read.refusal ?? 'the server has no record of it in this run' };
					}
				} catch (error) {
					const failure = errorMessage(error);
					for (const n of batch) nodeErrors[`${n.runId}/${n.nodeKey}`] = { failure };
				}
			})
		);
	}
	const loadNodeError = (n: RunNode) => loadNodeErrors([n]);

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
		const n = nodes.find((x) => `${x.runId}/${x.nodeKey}` === f.id);
		if (n) void loadNodeError(n);
	}

	// ---- the node drawer ----
	let drawer = $state<string | null>(remembered('drawer', null));
	/** The statement a check's "In Statements" opened. */
	let statementFocus = $state<string | null>(null);
	/** A line of the drawer's node's code to show, from a traceback frame. */
	let codeLine = $state<number | null>(remembered('codeLine', null));
	$effect(() => {
		Object.assign(memory, { treeFilter, jobFilter, memberRun, select: selection.select, exclude: selection.exclude, tab, focus: $state.snapshot(focus), logQuery, drawer, codeLine });
	});

	const summary = $derived(summaryOf(counted, checks, active));
	/** Plan these: the plan page for the selection, as the job (or the group) would build it. */
	const planLink = $derived(
		selection.select.trim()
			? selectionHref(selection, { job: run?.kind === 'job_group' ? undefined : (run?.jobKey ?? undefined) })
			: null
	);

	// ---- actions ----
	let busy = $state<'cancel' | 'retry' | null>(null);
	/** What the last action couldn't do; a retry refusal names its jobs, and shows only while one of them can still be retried. */
	// `stopFirst` when a refused job was under way, so the refusal was of a rerun that stops it first.
	let actionError = $state<{ text: string; jobs: string[]; stopFirst?: boolean } | null>(null);
	// Read only while a retry refusal is shown.
	const retriable = $derived(new Set(groupRetryRows(detail?.children ?? [], nodes).flatMap((r) => r.jobs)));
	// Jobs running or still stopping. A refused stop-first rerun stays while its job is one, so "retry it once it ends"
	// doesn't vanish while it stops; once it has ended it can be retried, and the message stays until the next action.
	const underWay = $derived(new Set([...restartableJobs(detail?.children ?? []), ...latestAttempts(detail?.children ?? []).filter((r) => !!r.cancelRequestedAt && isActiveRun(r.status))].map((r) => r.jobKey ?? r.id)));
	const shownError = $derived(actionError && (!actionError.jobs.length || actionError.jobs.some((j) => retriable.has(j) || (actionError!.stopFirst && underWay.has(j)))) ? actionError.text : null);
	// Once it no longer applies it is gone for good: when the job can be retried again, its attempt has ended anew.
	$effect(() => {
		if (actionError && !shownError) actionError = null;
	});
	let cancelArmed = $state(false);

	/** Cancels the run on a second press, or at once when a dialog has `confirmed` it. */
	async function cancel(confirmed = false) {
		const scope = app.scope;
		if (!scope || !run) return;
		if (!cancelArmed && !confirmed) {
			cancelArmed = true;
			return;
		}
		cancelArmed = false;
		busy = 'cancel';
		actionError = null;
		try {
			await app.client.cancelRun(scope, run.id);
			detailRes.refresh();
		} catch (e) {
			actionError = { text: message(e), jobs: [] };
		} finally {
			busy = null;
		}
	}

	/** Cancels a job of this group run, or forces the cancel under way; resolves to why the server refused, else null. */
	async function cancelMember(jobKey: string, force: boolean): Promise<string | null> {
		const scope = app.scope;
		if (!scope || !run) return null;
		busy = 'cancel';
		try {
			await app.client.cancelGroupMember(scope, run.id, jobKey, force);
			detailRes.refresh();
			return null;
		} catch (e) {
			return message(e);
		} finally {
			busy = null;
		}
	}

	/**
	 * Reruns the selection, or the nodes `picked` names, kept within this run, alone or with what depends on it, and
	 * opens the new run; a refusal is thrown for the dialog to show. A group launches again, linked as this run's rerun;
	 * any other run starts a build within it, which the server keeps a run of this run's job, linked the same way.
	 */
	async function rerunSelection(downstream: boolean, picked: { select: string; exclude: string } = selection) {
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
		await startRerun(named?.job ?? null, named ? { select: named.narrowing.select, exclude: named.narrowing.exclude } : { select, exclude }, run?.command ?? null, runId);
	}

	/** Launches `job` narrowed to `words`, or with no job a build of them with the flags `command` carries, and opens the new run. */
	async function startRerun(job: string | null, words: { select: string[]; exclude: string[] }, command: readonly string[] | null, runId?: string) {
		const scope = app.scope;
		if (!scope || !run) return;
		const started = job ? await app.client.launchJob(scope, job, { ...words, runId }) : await app.client.launchAdhocRun(scope, { command: rerunBuildCommand(words, command), priority: 0 }, runId);
		await goto(to(`/runs/${started.id}`));
	}

	/** Runs this ended run's request again and opens the new run; a refusal says why here. */
	async function rerun(fromFailure: boolean) {
		const scope = app.scope;
		if (!scope || !run) return;
		busy = 'retry';
		actionError = null;
		try {
			const id = await app.client.rerunRun(scope, run.id, fromFailure);
			// Busy until the new run's page opens, so a second click can't start a second run.
			await goto(to(`/runs/${id}`));
		} catch (e) {
			actionError = { text: message(e), jobs: [] };
		} finally {
			busy = null;
		}
	}

	/** Retries jobs of this group run inside it, one request per job, stopping a running one first; a job that couldn't be retried says why. */
	async function retryMembers(jobs: readonly string[], scope: MemberRetryScope) {
		const location = app.scope;
		if (!location || !run) return;
		busy = 'retry';
		actionError = null;
		const failed: { job: string; why: string }[] = [];
		for (const job of jobs) {
			try {
				await app.client.retryGroupMember(location, run.id, job, scope);
			} catch (e) {
				failed.push({ job, why: message(e) });
			}
		}
		if (failed.length) actionError = { text: `Couldn't rerun ${failed.map((f) => `${f.job}: ${f.why}`).join('; ')}`, jobs: failed.map((f) => f.job), stopFirst: failed.some((f) => underWay.has(f.job)) };
		detailRes.refresh();
		busy = null;
	}

	return {
		rerun,
		retryMembers,
		/** A refusal is about the action that drew it: opening the menu again, to try something else, clears it. */
		clearActionError() {
			actionError = null;
		},
		detailRes,
		edgesRes,
		followRes,
		get events() {
			return events;
		},
		get runLogs() {
			return runLogs;
		},
		get output() {
			return output;
		},
		costRes,
		/** Whether the runs' events, output and statements have been read for every run the page follows; a count before would be a part. */
		get whole() {
			return followed.whole;
		},
		get cost() {
			return cost;
		},
		get detail() {
			return detail;
		},
		/** Lineage between the run's nodes; empty until it is read. */
		get edges() {
			return edges;
		},
		/** Whether the lineage of the nodes shown now has been read: until then no waiting node can be called ready. */
		get edgesKnown() {
			return edgesKnown;
		},
		get currentNodes() {
			return current;
		},
		/** A retried job's attempt before its latest, by the latest's run ID. */
		get previousAttempts() {
			return previousAttempts;
		},
		/** Each queued job and what holds it back, by run ID; null while no job is queued or the queue is unread. */
		get queued() {
			return queued;
		},
		/** A group run's nodes counted once each; a single job's run's nodes as they are. */
		get countedNodes() {
			return counted;
		},
		get run() {
			return run;
		},
		/** The version a group's jobs started from, which a job's row tags its own version against. */
		get baseVersion() {
			return startedFrom;
		},
		/** The versions a group's members started on, oldest first, when more than one; empty otherwise. */
		get versions() {
			return versions;
		},
		get newestStarted() {
			return newestStarted;
		},
		/** When a version was published, once read; null until then or when it's older than the read reaches. */
		/** Each version after the first, on the timeline at the moment it was published, once that is read. */
		get marks() {
			return versions.slice(1).flatMap((v) => {
				const at = published.get(v)?.publishedAt;
				return at ? [{ label: `v${v}`, at: Date.parse(at), title: `v${v} published ${formatStamp(at)}: jobs that started after it run on it` }] : [];
			});
		},
		publishedAt(generation: number | null) {
			return generation === null ? null : (published.get(generation)?.publishedAt ?? null);
		},
		/** When and by whom a version was published, once read. */
		publication(generation: number) {
			return published.get(generation) ?? null;
		},
		get nodes() {
			return nodes;
		},
		get nodeGroups() {
			return nodeGroups;
		},
		get shownNodes() {
			return shownNodes;
		},
		/** The log's filter text: the one filter the log has. */
		get memberRun() {
			return openMember;
		},
		openJob,
		get treeFilter() {
			return treeFilter;
		},
		set treeFilter(state: RowState | null) {
			treeFilter = state;
		},
		get jobFilter() {
			return jobFilter;
		},
		set jobFilter(outcome: string | null) {
			jobFilter = outcome;
		},
		get logQuery() {
			return logQuery;
		},
		set logQuery(text: string) {
			logQuery = text;
		},
		/** A quick filter's click: its words in the log's filter text, or out again. */
		toggleLog,
		/** Whether a quick filter's words are all in the log's filter text: it reads as pressed. */
		logHolds(text: string) {
			return holdsText(logQuery, text);
		},
		get active() {
			return active;
		},
		get progress() {
			return progress;
		},
		get banners() {
			return banners;
		},
		get statements() {
			return statements;
		},
		get selected() {
			return selected;
		},
		selection,
		get focus() {
			return focus;
		},
		clearFocus() {
			focus = null;
		},
		showInLog,
		get errorsReadable() {
			return errorsReadable;
		},
		/** What made the run fail, failed audits and nodes, with the error text read so far. */
		get failures() {
			return failures;
		},
		loadFailureText,
		loadNodeError,
		loadNodeErrors,
		/** The error read for a failed node, once it has been. */
		nodeError(n: RunNode): RunNodeError | null {
			const found = nodeErrors[`${n.runId}/${n.nodeKey}`];
			return found && 'nodeKey' in found ? found : null;
		},
		/** Why a failed node's error could not be read. */
		nodeErrorFailure(n: RunNode): string | null {
			const found = nodeErrors[`${n.runId}/${n.nodeKey}`];
			return found && 'failure' in found ? found.failure : null;
		},
		get drawer() {
			return drawer;
		},
		openDrawer,
		get codeLine() {
			return codeLine;
		},
		/** A traceback frame in a node's own code: the drawer, at that line of its code. */
		openCode(key: string, line: number) {
			drawer = key;
			codeLine = line;
		},
		get excluded() {
			return excluded;
		},
		/** What this page remembers for Back: components keep their own parts here too. */
		memory,
		get statementFocus() {
			return statementFocus;
		},
		/** A check's query: the Statements tab, filtered to its node, with that statement open. */
		showStatement(statementId: string, nodeKey: string) {
			focus = { label: nodeLabel(nodeKey), keys: [nodeKey], tab: 'statements' };
			statementFocus = statementId;
			tab = 'statements';
		},
		/** A click on a node's row, bar or card opens it: the drawer, and the log narrowed to it. The selection is its tick box's. */
		clickNode: openDrawer,
		get summary() {
			return summary;
		},
		get planLink() {
			return planLink;
		},
		get showDetails() {
			return showDetails;
		},
		/** Details and the node drawer share the right-hand panel: opening one closes the other. */
		toggleDetails() {
			showDetails = !showDetails;
			if (showDetails && drawer) openDrawer(null);
		},
		get tab() {
			return tab;
		},
		set tab(value: BottomTab) {
			switchTab(value);
		},
		selectNode,
		tick,
		clearSelection,
		rerunSelection,
		rerunCommand,
		focusNode,
		get busy() {
			return busy;
		},
		get actionError() {
			return shownError;
		},
		get cancelArmed() {
			return cancelArmed;
		},
		disarmCancel() {
			cancelArmed = false;
		},
		cancel,
		cancelMember
	};
}

export type RunDetailState = ReturnType<typeof createRunDetailState>;
