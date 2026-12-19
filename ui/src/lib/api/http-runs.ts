import type { components } from '$control/schema.d.ts';
import { isActiveRun, isUnfinishedNode, UNFINISHED_NODE_STATUSES } from '$lib/status';
import { shellQuote } from '$lib/run/command';
import type { Capability, Principal } from './types';
import type { AdhocRunCheck, CancelProgress, GroupPlanMember, GroupPlanWaits, GroupRootFailure, LaunchVerb, NodeCounts, NodeKind, PlanChanged, PlanDocument, PlanPage, PlanPageSection, PlannedNode, PlanResult, PlanWarning, WorkPlan, QueueEntry, QueueWait, Run, RunDetail, RunListQuery, RunNode, RunNodeStatus, RunRow, RunRowPage, RunRowQuery, RunTabCounts, UnreadableRun, RunEvent, RunEventCheck, RunEventLevel, RunOutputLine, RunStatement, RunStatementPage, IgnoredAuditFailure, RunCostRow, CostGroup, CostSummary, PriceSource, NodeBuildCost } from './types/operate';
import { RECALL_EVENT_TYPES, SCHEDULER_FACTS, variablesOf } from './types/operate';

type Wire = components['schemas'];

/** The server lists at most this many runs per request; tabs, filters and pages apply to them. */
export const RUN_WINDOW = 1000;

const PERSON = 'principal:';

/** The location's answer to a plan request: the plan, `sqb plan`'s own error, or a superseded plan. */
/** A plan's failure as `sqb plan` prints it: the code and message, then the help line that carries the fix. */
type PlanFailure = { code?: string; message?: string; help?: string | null; replaced_by?: { command: string[]; job?: { job_key: string; select?: string[]; exclude?: string[] } | null } };
const planFailureText = ({ code, message, help }: PlanFailure) => [code, message].filter(Boolean).join(': ') + (help ? `\nhelp: ${help}` : '');

/**
 * The plan in a location's answer, or why there is none. A job group's plan lists its members in the group's order, each
 * with its own plan summary or failure; `requestId` is the caller's to add.
 */
export function planResultOf(outcome: Wire['LocationWorkOutcome']): PlanResult | { plan: null; members: GroupPlanMember[]; error: null } {
	if (outcome.kind === 'superseded') return { plan: null, error: 'A new version was published or the project files changed. Please plan again.' };
	if (outcome.kind !== 'plan') return { plan: null, error: 'The location answered with something other than a plan' };
	const document = outcome.document as { error?: PlanFailure; command?: string; members?: ({ job: string; stage: number; summary?: Partial<PlanDocument>; error?: PlanFailure } & WirePlanWaits)[] };
	const failure = document.error;
	if (failure?.replaced_by) {
		const replaced = failure.replaced_by;
		const job = replaced.job ? { jobKey: replaced.job.job_key, select: replaced.job.select ?? [], exclude: replaced.job.exclude ?? [] } : null;
		return { plan: null, error: failure.message ?? 'Replaced by a newer plan', replacedBy: { command: replaced.command, job } };
	}
	if (failure?.code === 'plan_cancelled') return { plan: null, error: failure.message ?? 'Cancelled', cancelled: true };
	if (document.error) return { plan: null, error: planFailureText(document.error) };
	if (document.command === 'clone' || document.command === 'janitor') return workPlanOf(document as WireWorkPlan);
	if (!document.members) return planOf(document as Partial<PlanDocument>);
	const members: GroupPlanMember[] = [];
	for (const member of document.members) {
		const waits = planWaitsOf(member);
		const at = { job: member.job, stage: member.stage, ...(waits ? { waits } : {}) };
		if (member.error) {
			members.push({ ...at, plan: null, error: planFailureText(member.error) });
			continue;
		}
		const planned = planOf(member.summary ?? {});
		if (!planned.plan) return { plan: null, error: `${member.job}: ${planned.error}` };
		members.push({ ...at, plan: planned.plan, error: null });
	}
	return { plan: null, members, error: null };
}

/** What a group plan's member waits for, as `PlanMember` names it. */
type WirePlanWaits = Pick<Wire['PlanMember'], 'waits_for' | 'not_waited_for' | 'reasons' | 'not_before' | 'start_by'>;

/** A planned member's waits; null from a server that doesn't report them. */
function planWaitsOf(member: WirePlanWaits): GroupPlanWaits | null {
	if (!member.waits_for) return null;
	return {
		waitsFor: member.waits_for,
		notWaitedFor: member.not_waited_for ?? [],
		reasons: (member.reasons ?? []).map((r) => ({ upstreamJob: r.upstream_job, fromNode: r.from_node, toNode: r.to_node })),
		startBy: member.start_by ?? null,
		notBefore: member.not_before ?? null
	};
}

/** A clone or janitor plan as the location answers it: a clone's targets, or `sqb janitor --json`'s report, with the nodes the run would touch. */
type WireWorkPlan = {
	command: 'clone' | 'janitor';
	from?: string;
	to?: string;
	nodes?: PlannedNode[];
	plan?: {
		kept_in_use?: { name: string; in_use?: { readers?: string[] } | null }[];
		skipped_objects?: { name: string; reason: string }[];
		retained_archives?: { name: string; expires_at: string }[];
		blocked_schemas?: { name: string }[];
	} | null;
};

/** A clone or janitor plan as the page shows it, or why it can't be shown. */
function workPlanOf(document: WireWorkPlan): { plan: null; work: WorkPlan; error: null } | { plan: null; error: string } {
	if (!Array.isArray(document.nodes)) return { plan: null, error: `The server sent a ${document.command} plan without its nodes` };
	if (document.command === 'clone') {
		if (!document.from || !document.to) return { plan: null, error: 'The server sent a clone plan without its targets' };
		return { plan: null, work: { command: 'clone', from: document.from, to: document.to, nodes: document.nodes }, error: null };
	}
	const report = document.plan ?? {};
	const kept = [
		...(report.kept_in_use ?? []).map((k) => ({ name: k.name, reason: k.in_use?.readers?.length ? `in use, read by ${k.in_use.readers.join(', ')}` : 'in use' })),
		...(report.skipped_objects ?? []).map((k) => ({ name: k.name, reason: k.reason })),
		...(report.retained_archives ?? []).map((a) => ({ name: a.name, reason: `archive, kept until ${a.expires_at.slice(0, 10)}` }))
	];
	return { plan: null, work: { command: 'janitor', nodes: document.nodes, kept, blockedSchemas: (report.blocked_schemas ?? []).map((b) => b.name) }, error: null };
}

/** A plan summary as the page shows it, or why it can't be shown. */
function planOf(document: Partial<PlanDocument>): { plan: PlanDocument; error: null } | { plan: null; error: string } {
	const list = <T>(value: T[] | undefined): T[] => value ?? [];
	if (!document.sections || typeof document.migration_steps !== 'number') return { plan: null, error: 'The server sent a plan without its section counts' };
	return {
		plan: {
			selected_count: document.selected_count ?? 0,
			run_hooks: document.run_hooks,
			models: list(document.models),
			seeds: list(document.seeds),
			source_loads: list(document.source_loads),
			functions: list(document.functions),
			python_nodes: list(document.python_nodes),
			warnings: list(document.warnings),
			migrations: list(document.migrations),
			column_migrations: list(document.column_migrations),
			table_type_conversions: list(document.table_type_conversions),
			retention: list(document.retention),
			synced_copy: document.synced_copy ?? null,
			changed: document.changed ?? null,
			...(document.ignore_audit_failures ? { ignore_audit_failures: true } : {}),
			...(document.cant_run?.length ? { cant_run: document.cant_run } : {}),
			...(document.pages ? { pages: document.pages } : {}),
			sections: document.sections,
			migration_steps: document.migration_steps,
			...(document.warning_groups ? { warning_groups: document.warning_groups } : {}),
			...(document.note_groups ? { note_groups: document.note_groups } : {}),
			...(document.timings ? { timings: document.timings } : {})
		},
		error: null
	};
}

/** The plan list a section's rows join: models for model sections, `changed` lists for held-back and unchanged nodes. */
const SECTION_LIST: Record<PlanPageSection, keyof PlanDocument | 'held_back' | 'unchanged'> = {
	planning_error: 'models',
	window_before_cursor_start: 'models',
	full_refresh: 'models',
	query_changed: 'models',
	function_changed: 'models',
	config_changed: 'models',
	schema_changed: 'models',
	first_run: 'models',
	renamed: 'models',
	routine_models: 'models',
	migrations: 'migrations',
	column_migrations: 'column_migrations',
	table_type_conversions: 'table_type_conversions',
	retention: 'retention',
	loader_reloads: 'source_loads',
	loader_loads: 'source_loads',
	source_reloads: 'source_loads',
	source_loads: 'source_loads',
	changed_functions: 'functions',
	functions: 'functions',
	first_run_seeds: 'seeds',
	changed_seeds: 'seeds',
	unchanged_seeds: 'seeds',
	python_nodes: 'python_nodes',
	held_back: 'held_back',
	unchanged: 'unchanged',
	warnings: 'warnings',
	notes: 'warnings'
};

/** A warning once, however many pages bring it. */
const warningKey = (w: PlanWarning) => `${w.model_name ?? ''}\u0000${w.message}`;

/**
 * `plan` with one more page of a section: its rows join their list, with the `--changed` runs, warnings and
 * cursor window starts of its models, and the section's loaded count moves on.
 */
export function mergePlanPage(plan: PlanDocument, section: PlanPageSection, page: PlanPage): PlanDocument {
	const pages = { ...plan.pages, [section]: page.section_total ?? page.total };
	const loaded = { ...plan.loaded, [section]: (plan.loaded?.[section] ?? 0) + page.rows.length };
	const seen = new Set(plan.warnings.map(warningKey));
	const extra = [...(page.warnings ?? []), ...(section === 'warnings' || section === 'notes' ? (page.rows as PlanWarning[]) : [])].filter((w) => !seen.has(warningKey(w)) && (seen.add(warningKey(w)), true));
	const starts = page.cursor_window_starts ?? {};
	const synced_copy = plan.synced_copy && Object.keys(starts).length ? { ...plan.synced_copy, cursor_window_starts: { ...plan.synced_copy.cursor_window_starts, ...starts } } : plan.synced_copy;
	const runs = plan.changed && page.runs.length ? { ...plan.changed, runs: [...plan.changed.runs, ...page.runs] } : plan.changed;
	const next: PlanDocument = { ...plan, pages, loaded, synced_copy, changed: runs, warnings: [...plan.warnings, ...extra] };
	const list = SECTION_LIST[section];
	if (list === 'warnings') return next;
	if (list === 'held_back' || list === 'unchanged') {
		if (!next.changed) return next;
		return list === 'held_back'
			? { ...next, changed: { ...next.changed, held_back: [...next.changed.held_back, ...(page.rows as PlanChanged['held_back'])] } }
			: { ...next, changed: { ...next.changed, unchanged: [...next.changed.unchanged, ...(page.rows as string[])] } };
	}
	return { ...next, [list]: [...(next[list] as unknown[]), ...page.rows] };
}

/** The refused word, which servers before it was added don't send. */
type WithErrorLocation = { error_location?: AdhocRunCheck['errorLocation'] };

/** The server's dry run of an ad-hoc command. */
export function toAdhocCheck(wire: Wire['AdhocCheck']): AdhocRunCheck {
	return {
		verb: (wire.verb ?? null) as LaunchVerb | null,
		selection: wire.selection,
		writeSet: wire.write_set,
		settings: wire.settings,
		variables: variablesOf(wire),
		permissions: wire.permissions.map((p) => ({ action: p.action as Capability, allowed: p.allowed, reason: p.reason ?? null })),
		error: wire.error ?? null,
		errorLocation: (wire as WithErrorLocation).error_location ?? null,
		launchable: wire.launchable,
		stillRunning: (wire.still_running ?? []).map((r) => ({ run: r.run, failed: r.failed, skipped: r.skipped }))
	};
}

/** The person who asked to cancel a run, by display name and principal ID; other actors aren't named. */
function cancellerOf(wire: Wire['RunRecord']): Principal | null {
	if (!wire.cancelled_by?.startsWith(PERSON)) return null;
	const id = wire.cancelled_by.slice(PERSON.length);
	return { kind: 'user', name: id, displayName: wire.canceller_name ?? id };
}

/**
 * A cancel and how the server stopped the run's worker: the signals it sent, the grace it gave and the exit code it ended
 * the run with. Kept once a cancelled run has ended, so it says how its cancel went; null for any other ended run.
 */
function cancelOf(run: Run, wire: Wire['RunRecord']): CancelProgress | null {
	const active = isActiveRun(run.status);
	if (!wire.cancel_requested_at || !(active || (run.status === 'cancelled' && wire.ended_at))) return null;
	const stop = wire.worker_stop;
	return {
		requestedAt: wire.cancel_requested_at,
		requestedBy: cancellerOf(wire),
		sigtermAt: stop?.sigterm_at ?? null,
		graceSeconds: stop?.grace_seconds ?? 0,
		stoppingUntil: active ? (wire.stopping_until ?? null) : null,
		sigkillAt: stop?.sigkill_at ?? null,
		exitCode: stop?.exit_code ?? null,
		terminatedAt: active ? null : (wire.ended_at ?? null)
	};
}

/** Who requested a run: a person by display name and principal ID, otherwise the trigger or system actor. */
export function requesterOf(wire: Wire['RunRecord']): Principal {
	if (wire.requested_by.startsWith(PERSON)) {
		const id = wire.requested_by.slice(PERSON.length);
		return { kind: 'user', name: id, displayName: wire.requester_name ?? id };
	}
	const actor = wire.requested_by;
	const kind = actor === 'system:scheduler' ? 'scheduler' : actor === 'system:sensor' ? 'sensor' : 'system';
	const name = wire.trigger_name ?? actor;
	return { kind, name, displayName: name };
}

function countsOf(wire: Wire['RunRecord']): NodeCounts {
	const c = wire.node_counts_json;
	const n = (key: string) => c[key] ?? 0;
	return {
		success: n('success'),
		warn: n('warn'),
		failed: n('failed') + n('cancelled'),
		skipped: n('skipped'),
		notRun: n('not_run'),
		running: n('running'),
		pending: n('pending')
	};
}

export function toRun(wire: Wire['RunRecord'], locationId: string, childRunCount: number): Run {
	return {
		id: wire.run_id,
		kind: wire.kind,
		origin: wire.origin,
		status: wire.status,
		statusReason: wire.status_reason ?? null,
		cancelRequestedAt: isActiveRun(wire.status) ? (wire.cancel_requested_at ?? null) : null,
		cancelForced: wire.cancel_forced ?? false,
		// A group's cancel stops each running member as the group, not as the person.
		...(wire.cancelled_by ? { cancelledBy: { name: wire.canceller_name ?? null, group: wire.cancelled_by === 'system:group', reason: wire.cancel_reason ?? null } } : {}),
		failure: wire.failure ? { phase: wire.failure.phase, code: wire.failure.code ?? null, message: wire.failure.message ?? null, help: (wire.failure as { help?: string | null }).help ?? null } : null,
		jobKey: wire.job_key ?? null,
		parentRunId: wire.parent_run_id ?? null,
		rootRunId: wire.root_run_id,
		childRunCount,
		waitingFor: (wire.waiting_for ?? []).map((w) => ({ nodeKey: w.node_key, runId: w.run_id ?? null, jobKey: w.job_key ?? null })),
		triggerId: wire.trigger_id ?? null,
		triggerName: wire.trigger_name ?? null,
		tickId: wire.tick_id ?? null,
		tickScheduledFor: null,
		rerunOfRunId: wire.rerun_of_run_id ?? null,
		memberAttempt: wire.member_attempt ?? null,
		narrowing: wire.narrowing ?? null,
		settings: wire.settings ?? {},
		variables: variablesOf(wire),
		command: wire.command ?? null,
		adhocJobs: wire.adhoc_jobs ?? [],
		work: { command: wire.work?.command ?? 'build', cloneFrom: wire.work?.clone_from ?? null },
		window: wire.window ? { start: String(wire.window.start), end: String(wire.window.end) } : null,
		requestedBy: requesterOf(wire),
		priority: wire.priority,
		rewriteHistory: wire.rewrite_history,
		locationId,
		target: wire.target,
		snapshotId: wire.snapshot_id,
		snapshotGeneration: wire.snapshot_generation ?? null,
		gitRevision: wire.git_revision ?? null,
		queuedAt: wire.queued_at,
		launchedAt: wire.launched_at ?? null,
		startedAt: wire.started_at ?? null,
		endedAt: wire.ended_at ?? null,
		lastHeartbeatAt: wire.last_heartbeat_at ?? null,
		nodeCounts: countsOf(wire),
		ignoredAuditFailures: wire.ignored_audit_failures ?? 0,
		versionPolicy: wire.version_policy ?? null,
		skippedVersions: (wire.skipped_versions ?? []).map((s) => ({ generation: s.generation, job: s.job_key ?? '', reason: s.reason_code, message: s.message })),
		staleReads: (wire.stale_reads ?? []).map((s) => ({ nodeKey: s.node_key, builtOn: s.built_on_generation, changedIn: s.changed_in_generation, builtByRunId: s.built_by_run_id })),
		notWaitedFor: (wire.not_waited_for ?? []).map((n) => ({ jobKey: n.job_key, runId: n.run_id ?? null, status: n.status ?? null }))
	};
}

/** Runs keyed by id, each with its number of child runs in the listing. */
/** The queue in claim order; a run the read sent without queue state (it started meanwhile) is left out. */
export function queueEntriesOf(wires: Wire['RunRecord'][], locationId: string): QueueEntry[] {
	const runs = toRuns(wires, locationId);
	return wires.flatMap((wire, i) => (wire.queue ? [{ run: runs[i], position: wire.queue.position, waits: wire.queue.waits.map(toQueueWait) }] : []));
}

function toQueueWait(wait: Wire['QueueWait']): QueueWait {
	switch (wait.kind) {
		case 'pool_full':
			return { kind: wait.kind, pool: wait.pool, holders: wait.holders };
		case 'earlier_run':
			return { kind: wait.kind, runId: wait.run_id ?? null, pool: wait.pool };
		case 'database_file':
			return { kind: wait.kind, file: wait.file, holders: wait.holders };
		case 'earlier_file_run':
			return { kind: wait.kind, runId: wait.run_id ?? null, file: wait.file };
		case 'upstream_job':
			return { kind: wait.kind, runId: wait.run_id, jobKey: wait.job_key, attempt: wait.attempt ?? null };
		case 'job_running':
		case 'group_parent':
			return { kind: wait.kind, runId: wait.run_id };
		case 'retry_delay':
			return { kind: wait.kind, attempt: wait.attempt, dueAt: wait.due_at };
		case 'not_before':
			return { kind: wait.kind, time: wait.time, timezone: wait.timezone, dueAt: wait.due_at };
	}
}

export function toRuns(wires: Wire['RunRecord'][], locationId: string): Run[] {
	const children = new Map<string, number>();
	for (const w of wires) if (w.parent_run_id) children.set(w.parent_run_id, (children.get(w.parent_run_id) ?? 0) + 1);
	return wires.map((w) => toRun(w, locationId, children.get(w.run_id) ?? 0));
}

/** Listed runs under a run-list query, newest first. */
export function runsMatching(runs: Run[], query: RunListQuery): Run[] {
	const matching = runs.filter(
		(r) =>
			(!query.jobKey || r.jobKey === query.jobKey) &&
			(!query.triggerId || r.triggerId === query.triggerId) &&
			(!query.parentRunId || r.parentRunId === query.parentRunId) &&
			(!query.topLevelOnly || !r.parentRunId) &&
			(!query.statuses?.length || query.statuses.includes(r.status)) &&
			(!query.kinds?.length || query.kinds.includes(r.kind)) &&
			(!query.origins?.length || query.origins.includes(r.origin)) &&
			(!query.since || r.queuedAt >= query.since) &&
			(!query.until || r.queuedAt < query.until)
	);
	return query.limit === undefined ? matching : matching.slice(0, query.limit);
}

function rowOf(run: Run, wire: Wire['RunRecord']): RunRow {
	const c = run.nodeCounts;
	const total = c.success + c.warn + c.failed + c.skipped + c.notRun + c.running + c.pending;
	return {
		run,
		progress: { done: total - c.running - c.pending, total },
		waits: [],
		cancelRequestedAt: run.cancelRequestedAt,
		rerunFromFailureCount: UNFINISHED_NODE_STATUSES.reduce((sum, status) => sum + (wire.node_counts_json[status] ?? 0), 0)
	};
}

function inTab(run: Run, tab: RunRowQuery['tab']): boolean {
	if (tab === 'active') return isActiveRun(run.status);
	if (tab === 'queued') return run.status === 'queued';
	if (tab === 'failed') return run.status === 'failed';
	if (tab === 'cancelled') return run.status === 'cancelled';
	return true;
}

/** Whether a run passes a runs-list query, apart from its tab. A node filter is the server's: only matching runs were listed. */
function matches(run: Run, query: RunRowQuery): boolean {
	const f = query.filter ?? {};
	const lower = (xs?: string[]) => (xs?.length ? xs.map((x) => x.toLowerCase()) : null);
	if (query.parentRunId) {
		if (run.parentRunId !== query.parentRunId) return false;
	} else if (!query.includeChildren && run.parentRunId) return false;
	if (query.since && run.queuedAt < query.since) return false;
	if (query.until && run.queuedAt >= query.until) return false;
	if (f.kinds?.length && !f.kinds.includes(run.kind)) return false;
	if (f.origins?.length && !f.origins.includes(run.origin)) return false;
	if (f.statuses?.length && !f.statuses.includes(run.status)) return false;
	const ids = lower(f.ids)?.map((id) => id.replace(/^run-/, ''));
	if (ids && !ids.some((id) => run.id.toLowerCase().startsWith(id))) return false;
	const jobs = lower(f.jobKeys);
	if (jobs && !jobs.includes((run.jobKey ?? '').toLowerCase())) return false;
	const trigger = (run.triggerName ?? '').toLowerCase();
	const schedules = lower(f.schedules);
	if (schedules && !(run.origin === 'schedule' && schedules.includes(trigger))) return false;
	const sensors = lower(f.sensors);
	if (sensors && !(run.origin === 'sensor' && sensors.includes(trigger))) return false;
	const by = lower(f.requestedBy);
	if (by && !by.includes(run.requestedBy.name.toLowerCase()) && !by.includes(run.requestedBy.displayName.toLowerCase())) return false;
	const text = f.text?.trim().toLowerCase() ?? '';
	if (text && !`${run.id} ${run.jobKey ?? ''} ${run.triggerName ?? ''} ${run.requestedBy.name} ${run.requestedBy.displayName}`.toLowerCase().includes(text)) return false;
	return true;
}

/** One page of the listing under a runs-list query; the cursor is an offset into the newest runs. */
export function runRowPage(wires: Wire['RunRecord'][], locationId: string, query: RunRowQuery): RunRowPage {
	const runs = toRuns(wires, locationId);
	const matching = runs.flatMap((run, i) => (matches(run, query) && inTab(run, query.tab) ? [rowOf(run, wires[i])] : []));
	const offset = Number(query.cursor ?? 0) || 0;
	const limit = query.limit ?? 50;
	return {
		rows: matching.slice(offset, offset + limit),
		unreadable: [],
		nextCursor: offset + limit < matching.length ? String(offset + limit) : null
	};
}

/** A rows cursor: the offset into the matching rows, then `+N` when N windows older than the newest are loaded. */
export function parseRunCursor(cursor: string | null | undefined): { offset: number; older: number } {
	const [offset, older] = (cursor ?? '0').split('+');
	return { offset: Number(offset) || 0, older: Number(older) || 0 };
}

/** Whether a window of runs was full: its runs and the rows it couldn't read together reached the server's page size, so older runs may follow. */
export const fullWindow = (window: Wire['RunListing']) => window.runs.length + window.unreadable.length === RUN_WINDOW;

/** Where a window ends, for the next to continue after: the older of its last run and its last unreadable row, as the server orders them, by queue time and then id. */
export function windowEnd({ runs, unreadable }: Wire['RunListing']): { queued_at: string; run_id: string } | undefined {
	const tail = [runs.at(-1), unreadable.at(-1)].filter((row) => row !== undefined);
	return tail.sort((a, b) => queuedOrder(a, b))[0];
}

/** Older first: by queue time to the nanosecond, as the server compares it, then by id. */
function queuedOrder(a: { queued_at: string; run_id: string }, b: { queued_at: string; run_id: string }) {
	return preciseTime(a.queued_at).localeCompare(preciseTime(b.queued_at)) || a.run_id.localeCompare(b.run_id);
}

/** A UTC time with its fraction padded to nine digits, so times compare as strings whatever precision each was written with. */
const preciseTime = (at: string) => at.replace(/(?:\.(\d*))?Z$/, (_, fraction: string | undefined) => `.${(fraction ?? '').padEnd(9, '0')}Z`);

/** The rows a listing couldn't read, as the page names them. */
export const toUnreadableRuns = (windows: Wire['RunListing'][]): UnreadableRun[] => windows.flatMap((w) => w.unreadable.map((u) => ({ id: u.run_id, queuedAt: u.queued_at, error: u.error })));

/** A page over the loaded windows, newest first; once they run out and the oldest was full, the next page loads one more window. */
export function runRowPageOver(windows: Wire['RunListing'][], locationId: string, query: RunRowQuery): RunRowPage {
	const { offset, older } = parseRunCursor(query.cursor);
	const page = runRowPage(windows.flatMap((w) => w.runs), locationId, { ...query, cursor: String(offset) });
	const more = windows.length > 0 && fullWindow(windows[windows.length - 1]);
	const next = page.nextCursor ?? (more ? String(offset + page.rows.length) : null);
	const loaded = page.nextCursor ? older : older + 1;
	return { rows: page.rows, unreadable: toUnreadableRuns(windows), nextCursor: next !== null && loaded ? `${next}+${loaded}` : next };
}

export function runTabCountsOf(wires: Wire['RunRecord'][], locationId: string, query: RunRowQuery): RunTabCounts {
	const runs = toRuns(wires, locationId).filter((run, i) => matches(run, query));
	return {
		active: runs.filter((r) => isActiveRun(r.status)).length,
		queued: runs.filter((r) => r.status === 'queued').length
	};
}

function nodeStatus(status: string): RunNodeStatus {
	return (['pending', 'running', 'success', 'warn', 'failed', 'skipped', 'cancelled'] as const).find((s) => s === status) ?? 'not_run';
}

const MODEL_KINDS = ['view', 'table', 'incremental'] as const;
const OTHER_KINDS = ['source', 'loader', 'seed', 'asset', 'udf', 'table_fn'] as const;

/** A run node's kind: a model's by its materialization in the run's snapshot, anything else's by its key. */
export function nodeKindOf(nodeKey: string, materialization: string | null | undefined): NodeKind | null {
	const prefix = nodeKey.slice(0, nodeKey.indexOf(':'));
	if (prefix === 'model') return MODEL_KINDS.find((k) => k === materialization) ?? null;
	return OTHER_KINDS.find((k) => k === prefix) ?? null;
}

export function toRunNode(wire: Wire['RunNodeRecord'], run: Run): RunNode {
	return {
		nodeKey: wire.node_key,
		kind: nodeKindOf(wire.node_key, wire.materialization),
		runId: run.id,
		jobKey: run.jobKey,
		status: nodeStatus(wire.status),
		attempt: run.memberAttempt ?? 1,
		startedAt: wire.started_at ?? null,
		endedAt: wire.ended_at ?? null,
		rowsAffected: wire.rows_affected ?? null,
		tableRows: wire.table_rows ?? null,
		rowsSoFar: wire.rows_so_far ?? null,
		noChangeReason: wire.no_change_reason ?? null,
		errorCode: wire.error_code ?? null,
		// The one error the list carries; any other is an audited read of that node's error.
		errorMessage: wire.missing_secret ?? null,
		errorLocation: null,
		errorDetail: null,
		skippedBecauseOf: wire.skipped_because_of ? { nodeKey: wire.skipped_because_of, runId: run.id, jobKey: run.jobKey } : null,
		action: wire.action ?? null,
		warningCount: wire.warning_count ?? 0
	};
}

/**
 * A run's detail from the listing and the nodes of the run and its child runs; parts with no server source stay empty.
 * Rerun from failure covers failed, cancelled, skipped and not-run nodes, as the server does.
 */
export function runDetailOf(run: Run, wire: Wire['RunRecord'], listed: Run[], nodes: RunNode[]): RunDetail {
	const byId = new Map(listed.map((r) => [r.id, r]));
	// A run selects exactly the nodes it has: queueing writes one per selected node, for a group run as for its members.
	const selection = [...new Set(nodes.map((n) => n.nodeKey))];
	return {
		run,
		parent: run.parentRunId ? (byId.get(run.parentRunId) ?? null) : null,
		children: listed.filter((r) => r.parentRunId === run.id).sort((a, b) => a.queuedAt.localeCompare(b.queuedAt)),
		nodes,
		cancel: cancelOf(run, wire),
		provenance:
			wire.snapshot_generation != null
				? {
						snapshotId: wire.snapshot_id,
						snapshotGeneration: wire.snapshot_generation,
						gitRevision: wire.git_revision ?? null,
						gitDirty: wire.git_dirty ?? false,
						imageId: wire.image_id ?? null,
						sqbVersion: wire.sqb_version ?? '',
						selection,
						exclude: wire.narrowing?.exclude ?? [],
						command: run.command ? `sqb ${run.command.map(shellQuote).join(' ')}` : null
					}
				: null,
		selection,
		waits: [],
		rerunFromFailureNodes: nodes.filter((n) => isUnfinishedNode(n.status)).map((n) => n.nodeKey),
		rerunOf: run.rerunOfRunId ? (byId.get(run.rerunOfRunId) ?? null) : null,
		reruns: listed.filter((r) => r.rerunOfRunId === run.id),
		rootFailures: []
	};
}

export function toRootFailure(wire: Wire['JobGroupRootFailure']): GroupRootFailure {
	return { jobKey: wire.job_key, nodeKey: wire.node_key ?? null, blockedJobs: wire.blocked_jobs, blockedNodes: wire.blocked_nodes, blockedNodeCount: wire.blocked_node_count };
}

/** A skipped node with its cause placed in the job run that holds it, by the node as read and that run. */
const resolvedOf = new WeakMap<RunNode, { runId: string; jobKey: string | null; node: RunNode }>();

/**
 * A run's nodes with its job runs' nodes. A group run's own rows repeat its job runs' nodes, so they
 * stay only for nodes no job run has, such as those of members that never started. The server names a
 * skip's cause by node key alone; one its own run doesn't hold is another job's: the job run that has
 * that node failed, cancelled or not run, the last to end where a retried job's attempts both do.
 */
export function groupRunNodes(own: RunNode[], children: RunNode[]): RunNode[] {
	const covered = new Set(children.map((n) => n.nodeKey));
	const inRun = new Set(children.map((n) => `${n.runId}\u0000${n.nodeKey}`));
	const holder = new Map<string, RunNode>();
	for (const n of children) {
		if (!isUnfinishedNode(n.status) || n.status === 'skipped') continue;
		const seen = holder.get(n.nodeKey);
		if (!seen || (n.endedAt ?? '') > (seen.endedAt ?? '')) holder.set(n.nodeKey, n);
	}
	const resolved = (n: RunNode): RunNode => {
		const why = n.skippedBecauseOf;
		const at = why && !inRun.has(`${n.runId}\u0000${why.nodeKey}`) ? holder.get(why.nodeKey) : undefined;
		if (!at) return n;
		// The same node with the same cause stays the same object, so a live page treats it as unchanged.
		const held = resolvedOf.get(n);
		if (held && held.runId === at.runId && held.jobKey === at.jobKey) return held.node;
		const node = { ...n, skippedBecauseOf: { nodeKey: why!.nodeKey, runId: at.runId, jobKey: at.jobKey } };
		resolvedOf.set(n, { runId: at.runId, jobKey: at.jobKey, node });
		return node;
	};
	return [...own.filter((n) => !covered.has(n.nodeKey)), ...children].map(resolved);
}

const KNOWN_EVENTS: ReadonlySet<string> = new Set(RECALL_EVENT_TYPES);
/** Scheduler facts are stored as `run_<fact>` events in the scheduler invocation. */
const SCHEDULER_EVENTS: ReadonlySet<string> = new Set(SCHEDULER_FACTS.map((f) => `run_${f}`));

/** An event type as the server stores it: a scheduler fact as its `run_<fact>` event. */
export function wireEventType(type: RunEvent['type']): string {
	return SCHEDULER_EVENTS.has(`run_${type}`) ? `run_${type}` : type;
}

/** Builds record a model under its materialization, while the run keys every model as `model:`. */
const MODEL_RESOURCE_KINDS: ReadonlySet<string> = new Set(['table', 'view', 'custom', 'snapshot']);

/**
 * The node a Recall row is about, as a run's nodes are keyed (`seed:countries`): its resource's kind and
 * name. Older servers sent no kind and name, and a `["<invocation>", "<node key>"]` resource ID instead;
 * any other resource ID is an opaque hash.
 */
export function recallNodeKey(row: { resource_id?: string | null; resource_kind?: string | null; resource_name?: string | null }): string | null {
	if (row.resource_kind && row.resource_name) return `${MODEL_RESOURCE_KINDS.has(row.resource_kind) ? 'model' : row.resource_kind}:${row.resource_name}`;
	const id = row.resource_id;
	if (!id?.startsWith('[')) return null;
	try {
		const parsed: unknown = JSON.parse(id);
		return Array.isArray(parsed) && typeof parsed[1] === 'string' ? parsed[1] : null;
	} catch {
		return null;
	}
}

function levelOf(severity: string | null | undefined): RunEventLevel {
	if (severity === 'warning' || severity === 'warn') return 'warn';
	if (severity === 'error' || severity === 'critical') return 'error';
	return severity === 'debug' ? 'debug' : 'info';
}

function durationText(ms: number | null | undefined): string {
	if (ms === null || ms === undefined) return '';
	return ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(1)} s`;
}

/**
 * A run event from its metadata. The server leaves payloads out because they can carry SQL and
 * error text, so the message is built from the type, counts, duration and error code only.
 * Event kinds the run page does not show (operations, node projections) are dropped.
 */
export function toRunEvent(wire: Wire['RunEventRecord'], runId: string): RunEvent | null {
	const scheduler = SCHEDULER_EVENTS.has(wire.event_type);
	if (!scheduler && !KNOWN_EVENTS.has(wire.event_type)) return null;
	if (wire.event_type.startsWith('operation_') && !wire.message) return null;
	const type = (scheduler ? wire.event_type.slice('run_'.length) : wire.event_type) as RunEvent['type'];
	const rows = wire.affected_rows ?? wire.row_count;
	const failure = [wire.error_type, wire.error_code].filter(Boolean).join(': ');
	const facts = [durationText(wire.duration_ms), rows === null || rows === undefined ? '' : `${rows} ${rows === 1 ? 'row' : 'rows'}`].filter(Boolean).join(' · ');
	const message = wire.message ? wire.message : type === 'requested' ? 'Requested' : type === 'cancel_requested' ? 'Cancel requested' : type === 'force_cancel_requested' ? 'Cancel forced' : wire.event_type.endsWith('_failed') ? failure || facts || 'no error code recorded' : type === 'audit_completed' ? '' : facts;
	return {
		id: wire.event_id,
		storageId: wire.storage_id,
		runId,
		producer: wire.invocation_id.startsWith('scheduler/') ? 'scheduler' : 'sqb',
		type,
		occurredAt: wire.occurred_at,
		// An event's severity is fixed by its type, so a check's result takes its level from its outcome; a failure its build ignored reads as a warning.
		level: type === 'audit_completed' ? checkLevelOf(wire) : levelOf(wire.severity),
		invocationId: wire.invocation_id,
		// A scheduler fact about one of a group's jobs names the job, not a node.
		nodeKey: wire.resource_kind === 'job' ? null : recallNodeKey(wire),
		...(wire.resource_kind === 'job' && wire.resource_name ? { jobKey: wire.resource_name } : {}),
		statementId: wire.statement_id ?? null,
		attempt: null,
		message,
		...(wire.error_code ? { errorCode: wire.error_code } : {}),
		check: type === 'audit_completed' ? checkOf(wire) : null,
		phase: wire.phase ? { phase: wire.phase, durationMs: wire.duration_ms ?? null, count: wire.phase_count ?? null, name: wire.phase_name ?? null, detail: wire.phase_detail ?? null } : null,
		...(wire.node_waits ? { nodeWaits: wire.node_waits.map((w) => ({ nodeKey: w.node_key, runId: w.run_id ?? null })) } : {})
	};
}

const CHECK_OUTCOMES: Record<string, RunEventCheck['outcome']> = { pass: 'passed', warn: 'warned', error: 'failed', not_run: 'not-run' };

function checkLevelOf(wire: Wire['RunEventRecord']): RunEventLevel {
	if (wire.outcome === 'error') return wire.check_ignored ? 'warn' : 'error';
	return wire.outcome === 'warn' ? 'warn' : 'info';
}

/** A check result's name, outcome and rows from its event; a column's check is named with its column as the CLI writes it, `unique (order_id)`, and a result with no name recorded is named by its outcome. */
export function checkOf(wire: Wire['RunEventRecord']): RunEventCheck {
	const name = wire.check_name ?? wire.outcome ?? 'check';
	return {
		name: wire.check_column ? `${name} (${wire.check_column})` : name,
		audit: wire.check_name ?? null,
		outcome: CHECK_OUTCOMES[wire.outcome ?? ''] ?? 'skipped',
		rows: wire.check_rows ?? null,
		rowsAre: wire.check_rows_are ?? null,
		evidenceRows: wire.check_evidence_rows ?? null,
		bindingKey: wire.check_binding_key ?? null,
		resultId: wire.check_result_id ?? null
	};
}

/** A run's ignored audit failures as the server lists them, run by run. */
export function toIgnoredAuditFailures(wire: Wire['RunIgnoredAuditFailure'][]): IgnoredAuditFailure[] {
	return wire.map((f) => ({
		runId: f.run_id,
		jobKey: f.job_key ?? null,
		at: f.occurred_at,
		checkId: f.binding_key ?? null,
		audit: f.audit_name,
		node: f.attached_target_name ?? null,
		column: f.attached_column_name ?? null,
		severity: f.severity,
		violationCount: f.violation_count ?? null
	}));
}

/** Statement metadata in start order; error text is never sent, only its type and code. */
export function toRunStatements(wire: Wire['RunStatementRecord'][], runId: string): RunStatement[] {
	return wire.map((s, i) => ({
		id: s.statement_id,
		runId,
		invocationId: s.invocation_id,
		sequence: i + 1,
		nodeKey: recallNodeKey(s) ?? s.resource_name ?? '',
		kind: s.statement_kind ?? s.purpose ?? 'statement',
		status: s.outcome === 'failed' ? 'failed' : s.outcome === 'cancelled' ? 'cancelled' : s.ended_at || s.outcome ? 'completed' : 'running',
		startedAt: s.started_at ?? '',
		endedAt: s.ended_at ?? null,
		rowsAffected: s.affected_rows ?? s.row_count ?? null,
		rowsSoFar: null,
		queryId: s.query_id ?? null,
		sqlRecorded: s.sql_available,
		error: [s.error_type, s.error_code].filter(Boolean).join(': ') || null
	}));
}

/** Captured lines and error text in time order; error text reads as stderr of its invocation. */
/** ANSI escape sequences: colours, cursor moves and the like. */
const ANSI = /\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b[@-Z\\-_]/g;

/**
 * Printed output as a terminal would leave it on screen. `sqb` redraws spinner and progress lines with
 * a carriage return, across chunks, so each stream's chunks are joined, split into lines, and each line
 * drops the carriage return of a CRLF ending, then keeps only what follows its last carriage return,
 * without escape codes; a line erased by `\r\x1b[K` stays blank. A line is timed by the chunk
 * it started in; runs of blank lines read as one.
 */
export function terminalLines(chunks: { invocationId: string; stream: 'stdout' | 'stderr'; at: string; text: string }[]): RunOutputLine[] {
	const out: RunOutputLine[] = [];
	for (const stream of Map.groupBy(chunks, (c) => `${c.invocationId}\u0000${c.stream}`).values()) {
		let line = '';
		let at = stream[0].at;
		const finish = () => {
			const shown = line.replace(/\r+$/, '').replace(ANSI, '').split('\r').at(-1)!.trimEnd();
			if (shown || out.at(-1)?.text) out.push({ invocationId: stream[0].invocationId, stream: stream[0].stream, at, text: shown, error: false });
			line = '';
		};
		for (const chunk of stream) {
			const parts = chunk.text.split('\n');
			parts.forEach((part, i) => {
				if (!line) at = chunk.at;
				line += part;
				if (i < parts.length - 1) finish();
			});
		}
		if (line) finish();
	}
	return out;
}

export function toRunOutput(wire: Wire['RunOutput']): RunOutputLine[] {
	const ordered = [...wire.lines].sort((a, b) => a.occurred_at.localeCompare(b.occurred_at) || (a.sequence ?? 0) - (b.sequence ?? 0));
	const lines = terminalLines(ordered.map((l) => ({ invocationId: l.invocation_id, stream: l.stream === 'stderr' ? 'stderr' : 'stdout', at: l.occurred_at, text: l.text })));
	const errors: RunOutputLine[] = wire.errors.map((e) => ({ invocationId: e.invocation_id, stream: 'stderr', at: e.occurred_at ?? '', text: e.message, error: true }));
	return [...lines, ...errors].sort((a, b) => a.at.localeCompare(b.at));
}

const COST_STATUSES: RunCostRow['status'][] = ['complete', 'partial', 'pending', 'collection_failed', 'unavailable'];

const PRICE_SOURCES: readonly PriceSource[] = ['config', 'rate_sheet', 'list_price', 'mixed'];

/** A price's source; dollars recorded before sources were came from the project's price. */
export const priceSource = (source: string | null | undefined, priced: boolean): PriceSource | null => {
	const known = PRICE_SOURCES.find((s) => s === source);
	return known ?? (priced ? 'config' : null);
};

const costStatus = (status: string): RunCostRow['status'] => COST_STATUSES.find((s) => s === status) ?? 'unavailable';

const toCostGroup = (g: Wire['CostGroup']): CostGroup => ({ key: g.key ?? null, credits: g.credits, usd: g.usd ?? null, seconds: g.seconds, runs: g.runs });

export function toCostSummary(wire: Wire['CostSummaryRecord']): CostSummary {
	return {
		since: wire.since,
		credits: wire.credits,
		usd: wire.usd ?? null,
		priceSource: priceSource(wire.usd_per_credit_source, wire.usd != null),
		runs: wire.runs,
		incompleteRuns: wire.incomplete_runs,
		byJob: wire.by_job.map(toCostGroup),
		byWarehouseSize: wire.by_warehouse_size.map(toCostGroup),
		byNode: wire.by_node.map(toCostGroup)
	};
}

export function toNodeBuildCosts(wire: Wire['NodeCostRecord'][]): NodeBuildCost[] {
	return wire.map((c) => ({
		buildRunId: c.run_id,
		runId: c.orchestration_run_id ?? null,
		startedAt: c.run_started_at,
		status: costStatus(c.status),
		credits: c.credits,
		usd: c.usd ?? null,
		priceSource: priceSource(c.usd_per_credit_source, c.usd != null),
		seconds: c.seconds,
		queryCount: c.query_count
	}));
}

/** Latest cost observations as numbers; a status the UI does not know reads as unavailable. */
export function toRunCostRows(wire: Wire['WarehouseResourceCostRecord'][]): RunCostRow[] {
	return wire.map((r) => ({
		buildRunId: r.run_id,
		runId: r.orchestration_run_id ?? null,
		resourceType: r.resource_type,
		resourceName: r.resource_name,
		// Catalog node keys are `kind:name`, and a resource's type is its node kind.
		nodeKey: r.resource_type === '_total' ? null : `${r.resource_type}:${r.resource_name}`,
		warehouseName: r.warehouse_name,
		warehouseSize: r.warehouse_size,
		queryCount: r.query_count,
		seconds: Number(r.attributed_seconds),
		bytesScanned: r.bytes_scanned,
		credits: Number(r.estimated_credits),
		usd: r.estimated_usd == null ? null : Number(r.estimated_usd),
		priceSource: priceSource(r.usd_per_credit_source, r.estimated_usd != null),
		status: costStatus(r.status),
		statementsExpected: r.statements_expected,
		statementsObserved: r.statements_observed
	}));
}
