// The facts the job page's view reads, what it asks of the app that shows it, and its pure helpers.

import type { JobKind, JobRow } from '@sqlstack/dagnet-ui/jobs';
import type { RunRef } from '@sqlstack/dagnet-ui/run-status';
import type { TriggerChanges } from '@sqlstack/dagnet-ui/trigger-changes.svelte';
import type { Trigger } from '@sqlstack/dagnet-ui/triggers';
import type { PoolUse, Run, RunVariable } from './runs';

type TimeOfDay = { time: string; timezone: string };

/** What the view shows of a job or job group; a host's own job type adds to it. */
export type JobFacts = JobRow & {
	/** Each pool the job takes, as published. */
	pools: PoolUse[];
	/** The most of the job's nodes a run builds at once; null where the server doesn't report it. */
	resolvedConcurrency: { limit: number } | null;
	/** Member jobs for groups, in run order; null for a job. */
	members: string[] | null;
	/** Null where the server doesn't report it, as for `targets`. */
	declaration: { sourceFile: string; line: number; code: string } | null;
	exclude: string[];
	/** The command's flags the job sets, without the variables. */
	settings: Record<string, string | boolean> | null;
	variables: RunVariable[];
	/** Null when the job applies to every target. */
	targets: string[] | null;
	/** A group's members as the graph draws them; null for a job or where the server doesn't report them. */
	groupMembers: readonly unknown[] | null;
	/** Groups this job belongs to. */
	memberOf: string[] | null;
};

/** One node-level reason a member waits for another: `from` in the upstream member feeds `to` in the waiting one. */
export type MemberLink = { from: string; to: string };

/** The member job selected on a group's graph, for the side panel. */
export type SelectedMember = {
	key: string;
	nodeCount?: number | null;
	description?: string;
	lastRun?: RunRef | null;
	/** The members it waits for; `through` is set on a wait another wait implies. */
	waits: { upstream: string; reasons: MemberLink[]; more: number; through?: string }[];
	/** Upstream members it reads without waiting for. */
	notWaited: { upstream: string; reasons: MemberLink[] }[];
	/** The time of day it stops waiting in a run a schedule or sensor starts; null when it always waits. */
	startBy: TimeOfDay | null;
	/** The time of day it doesn't start before in a run a schedule or sensor starts. */
	notBefore: TimeOfDay | null;
};

/** A node picked on the job's graph, as the side panel shows it. */
export type PickedNode = {
	key: string;
	/** What kind of node it is, in the product's words. */
	kind: string;
	description?: string | null;
	/** Its facts, one a row; `tone` draws a dot before the value, `at` adds how long ago that was and `path` keeps a file path's end in view. */
	facts: { label: string; value: string; tone?: string; at?: string; mono?: boolean; path?: boolean }[];
};

/** What the job page needs of the app that shows it, beyond the live values it takes as properties. */
export type JobHost<J extends JobFacts> = {
	/** An app path as the address to link to. */
	to(path: string): string;
	/** Opens the page a table row stands for, in a new tab with Ctrl, ⌘ or the middle button. */
	openRow(event: MouseEvent, path: string): void;
	/** The address of a node's own page. */
	nodeHref(key: string): string;
	/** The link from a picked node to its own page, such as "Open in Catalog ↗". */
	openNode: string;
	/** Pauses or turns on a schedule or sensor, through `changes` so the page shows the choice at once. */
	toggle(changes: TriggerChanges, trigger: Trigger): void;
	/** The tag of a run narrowed at launch, and what it means. */
	narrowingTag(narrowing: { select: string[]; exclude: string[] }, jobKey: string | null): { text: string; title: string };
	/** A pool the job takes, in plain words, and the other jobs sharing it. */
	poolText(use: PoolUse): { text: string; detail: string | null; clamped: boolean; shared: string[]; more: number };
	/** What the "Nodes at once" limit means for a job or a group. */
	concurrencyHelp(kind: JobKind): string;
	/** The Concurrency panel's help: one sentence, and the docs page behind it. */
	concurrency: { help: string; docs: string };
	/** The row saying what a run never shares with another, such as the tables it writes. */
	exclusive: { label: string; value: string; help: string };
	/** Why a variable's value is hidden, such as the permission it needs. */
	withheld: string;
	/** What else the job sets that changes how its runs end, each a line under Settings. */
	settingNotes?(job: J): { text: string; title: string; testid: string }[];
};

/** A job's recent finished runs, oldest first: what the side panel's strip and typical duration are worked out from. */
export function finishedRuns<R extends Pick<Run, 'endedAt'>>(runs: readonly R[]): R[] {
	return runs.filter((r) => r.endedAt).slice(0, 20).reverse();
}

/** The median duration of finished runs, in milliseconds; null when none has both times. */
export function typicalDuration(finished: readonly Pick<Run, 'startedAt' | 'endedAt'>[]): number | null {
	const took = finished.flatMap((r) => (r.startedAt && r.endedAt ? [Date.parse(r.endedAt) - Date.parse(r.startedAt)] : [])).sort((a, b) => a - b);
	return took.length ? took[Math.floor(took.length / 2)] : null;
}
