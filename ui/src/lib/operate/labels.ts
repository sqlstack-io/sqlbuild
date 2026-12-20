// Labels and tones for the OPERATE area's vocabulary. Pure; no side effects.

import { shortRunId } from '@sqlstack/dagnet-ui/run-id';
import { plural } from '$lib/format/plural';

import type {
	NodeAction,
	NodeCounts,
	PoolUse,
	RunEvent,
	TriggerKind
} from '$lib/api';

export { nodeStatusLabel, nodeStatusTone, NODE_STATUS_ORDER } from '@sqlstack/dagnet-ui/node-status';

/** What a clone or janitor run did to a node, in a few words; null where its status already says it. */
export const nodeActionLabel: Record<NodeAction, string | null> = {
	cloned: 'cloned',
	copied: 'copied',
	recreated_view: 'view recreated',
	recreated_function: 'function recreated',
	missing_in_origin: 'missing in origin',
	missing_dependency: 'upstream not copied',
	stale_input: 'origin input older',
	failed: null,
	archived: 'archived',
	deleted: 'deleted',
	dropped: 'dropped',
	recorded: 'recorded',
	pruned: 'pruned'
};

/** What a clone or janitor plan says its run would do to a node, in the words its run reports; an unknown action shows as sent. */
export const plannedActionLabel: Record<string, string> = {
	clone: 'clone (zero-copy)',
	copy: 'copy',
	recreate_view: 'recreate view',
	recreate_function: 'recreate function',
	archived: 'archive',
	deleted: 'delete',
	dropped: 'drop',
	recorded: 'record',
	pruned: 'prune'
};

export { overlapHelp, overlapPlain, jobPolicyText, onFailureText } from '@sqlstack/dagnet-ui/jobs';

export { describeNodeWaits, describeWait, nodeWaitTechnical, waitTechnical, waitText, type WaitPart } from '@sqlstack/dagnet-ui/queue';

/** What went wrong in a finished run, such as "3 failed, 12 skipped"; empty when nothing did. */
export function outcomeCounts(c: NodeCounts): string {
	const counted = (count: number, word: string) => (count ? `${count} ${word}` : null);
	return [counted(c.failed, 'failed'), counted(c.notRun, 'not run'), counted(c.skipped, 'skipped')].filter(Boolean).join(', ');
}

export { shortRunId };

/** How many of the jobs sharing a pool are named before "+N more". */
export const SHARED_SHOWN = 3;

/** The docs page the Concurrency panel links to. */
export const CONCURRENCY_DOCS = 'https://sqlbuild.com/docs/concepts/concurrency/';

/**
 * What the "Nodes at once" limit means. A group's limit is the target's, which each member job's run
 * uses unless the job sets its own.
 */
export function runConcurrencyHelp(kind: 'job' | 'job_group'): string {
	return kind === 'job_group' ? 'Members without their own limit run at most this many nodes together.' : "At most this many of the job's nodes run together in one run.";
}

/**
 * A pool the job takes, in plain words. Normally "supplier_api: takes 1 of 2", against the limit on
 * this server, with the cap as a quiet detail when the server lowered the project's limit. When the
 * job asks for more than this server allows, it takes the whole pool, and `clamped` says so: "Takes
 * the whole warehouse_heavy pool on this server (capped at 1; the project asks for 3)". The other
 * jobs and groups sharing it follow: the first `SHARED_SHOWN`, then `more`.
 */
export function poolText(use: PoolUse): { text: string; detail: string | null; clamped: boolean; shared: string[]; more: number } {
	const shared = use.sharedWith.slice(0, SHARED_SHOWN);
	const more = use.sharedWith.length - shared.length;
	if (use.clamped) {
		// copy-allow: the Concurrency panel's wording, agreed with the product owner
		return { text: `Takes the whole ${use.pool} pool on this server`, detail: `capped at ${use.serverLimit}; the project asks for ${use.amount}`, clamped: true, shared, more };
	}
	const capped = use.serverLimit < use.limit;
	// copy-allow: the Concurrency panel's wording, agreed with the product owner
	return { text: `${use.pool}: takes ${use.amount} of ${use.serverLimit}`, detail: capped ? `capped on this server; the project allows ${use.limit}` : null, clamped: false, shared, more };
}

export const triggerKindLabel: Record<TriggerKind, string> = {
	cron_schedule: 'Schedule',
	calendar_schedule: 'Calendar schedule',
	job_sensor: 'Job sensor',
	node_sensor: 'Data sensor',
	check_sensor: 'Check sensor',
	platform_sensor: 'Problem sensor',
	polling_sensor: 'Polling sensor'
};

export const triggerKindHelp: Record<TriggerKind, string> = {
	cron_schedule: 'Runs at times set by a cron expression (cron_schedule)',
	calendar_schedule: 'Runs at times listed by a calendar, computed ahead of time (calendar_schedule)',
	job_sensor: 'Calls its function when another job or group finishes (job_sensor)',
	node_sensor: 'Calls its function when a model or source is rebuilt, fails or gets new data (node_sensor)',
	check_sensor: 'Calls its function when a check, audit or SQL test fails or warns in a run (check_sensor)',
	platform_sensor: 'Calls its function when a problem is recorded, e.g. to post a message (platform_sensor)',
	polling_sensor: 'Calls its function every interval, which decides whether to start runs (polling_sensor)'
};

export const eventTone = (event: RunEvent): string =>
	event.level === 'error'
		? 'var(--sb-error)'
		: event.level === 'warn'
			? 'var(--sb-warning)'
			: event.producer === 'scheduler'
				? 'var(--sb-stale)'
				: event.type.endsWith('_completed')
					? 'var(--sb-success)'
					: 'var(--sb-running)';

export { formatSeconds } from '@sqlstack/ui-kit/time';

/** `HH:MM:SS.mmm` local time for event tables. */
export function clockTime(iso: string): string {
	const d = new Date(iso);
	const pad = (n: number, w = 2) => String(n).padStart(w, '0');
	return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}.${pad(d.getMilliseconds(), 3)}`;
}

/** The selectors a run of part of a job was narrowed with, as `sqb build` options. */
export function narrowingText(narrowing: { select: string[]; exclude: string[] }): string {
	return [narrowing.select.length ? `--select ${narrowing.select.join(' ')}` : '', narrowing.exclude.length ? `--exclude ${narrowing.exclude.join(' ')}` : ''].filter(Boolean).join(' ');
}

/**
 * The tag of a run narrowed at launch: `partial` when someone picked what it ran, as sensors and schedules don't count
 * it as a run of the job; `failures` for a run page's rerun of what a run didn't succeed (`failed:<id>+,run:<id>`), which counts.
 */
export function narrowingTag(narrowing: { select: string[]; exclude: string[] }, jobKey: string | null): { text: string; title: string } {
	const command = `sqb build ${narrowingText(narrowing)}`;
	const rerun = narrowing.select.length === 1 && !narrowing.exclude.length ? /^failed:(.+)\+,run:\1$/.exec(narrowing.select[0]) : null;
	const job = jobKey ?? 'the job';
	return rerun
		? { text: 'failures', title: `Reran what run ${rerun[1]} didn’t succeed, and downstream: ${command}` }
		: { text: 'partial', title: `Ran part of ${job}: ${command}. Sensors and schedules don’t count it as a run of ${job}` };
}

/** At most this many selectors, and this many characters of them, show in a run's title; longer selections show as a count. */
const INLINE_SELECTORS = 3;
const INLINE_SELECTION_CHARS = 60;

/**
 * A selection as one short line for a title: the selectors themselves when they are few and short, otherwise their
 * count, such as `101 nodes`, with the whole list in `full` for a tooltip or a copy button. An empty one is the whole project.
 */
export function selectionSummary(selectors: readonly string[], one = 'node', many = `${one}s`): { text: string; full: string | null } {
	const joined = selectors.join(' ');
	if (!selectors.length) return { text: 'whole project', full: null };
	if (selectors.length <= INLINE_SELECTORS && joined.length <= INLINE_SELECTION_CHARS) return { text: joined, full: null };
	return { text: plural(selectors.length, one, many), full: joined };
}

/** A node key as a run shows it: `seed:countries` reads `countries`; the kind shows elsewhere, and the full key on hover. */
export function nodeLabel(key: string): string {
	return key.replace(/^[a-z_]+:(?=.)/, '');
}
