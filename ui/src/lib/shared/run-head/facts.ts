import { shortRunId } from '@sqlstack/dagnet-ui/run-id';
import { plural } from '@sqlstack/ui-kit/counts';
import { formatAgo, formatDuration, formatStamp } from '@sqlstack/ui-kit/time';
import { runKindLabel, runOriginLabel } from '../run-labels';
import type { Run } from '../runs';

/**
 * One fact on the line beside a run's title. `chip` draws it as news to notice, `live` in the running colour, and
 * `note` marks where the app's own note about the run's versions goes.
 */
export type Fact = { text: string; href?: string; title?: string; live?: boolean; note?: boolean; chip?: boolean };

/** What an app knows of a run beyond the facts every run has. */
export type OwnFacts = {
	/** What the run did, when it wasn't a build. */
	work: Fact | null;
	/** How many nodes a rerun of a job selects, once the run's detail is read. */
	selected: number | null;
	/** How the run was narrowed and what it ran over, in the app's words: a narrowing's command, the runs it reran from, a window. */
	narrowed: Fact[];
	/** Member jobs a group retried inside the run. */
	retried: number;
	/** The versions the run went through when a newer one was published while it ran, oldest first, and what to say of them on hover. */
	versions: readonly number[];
	versionsTitle: string;
};

/** The facts beside a run's title that don't change as time passes, in order; a missing one leaves no separator behind. */
export function runFacts(run: Run, own: OwnFacts): Fact[] {
	const out: (Fact | null)[] = [
		{ text: runKindLabel[run.kind].toLowerCase() },
		own.work,
		run.parentRunId ? { text: `in job group ${shortRunId(run.parentRunId)}`, href: `/runs/${run.parentRunId}`, title: 'Open the job group run this job ran in' } : null,
		run.triggerId
			? { text: `${runOriginLabel[run.origin].toLowerCase()}${run.triggerName ? `: ${run.triggerName}` : ''}`, href: `/triggers/${run.triggerId}`, title: 'Open what started this run' }
			: run.rerunOfRunId
				? { text: `rerun of ${shortRunId(run.rerunOfRunId)}`, href: `/runs/${run.rerunOfRunId}` }
				: { text: runOriginLabel[run.origin].toLowerCase() },
		// A rerun of a job runs part of it or all: how much, beside the job's name.
		run.rerunOfRunId && run.jobKey && own.selected !== null ? { text: plural(own.selected, 'node'), title: 'The nodes this rerun selects' } : null,
		...own.narrowed,
		own.retried ? { text: `${own.retried} retried`, title: 'Member jobs the group retried inside this run' } : null,
		// A version published while the run went: a chip, from the first version to the newest, as news to notice.
		own.versions.length ? { text: `v${own.versions[0]} → v${own.versions.at(-1)}`, title: own.versionsTitle, chip: true } : null,
		run.versionPolicy === 'pinned' && run.snapshotGeneration !== null
			? { text: `pinned to v${run.snapshotGeneration}`, title: `Every job runs on v${run.snapshotGeneration}, the version the run started on (pin_version in the group's file); a newer version is used from the next run` }
			: null,
		run.skippedVersions.length ? { text: '', note: true } : null,
		{ text: `by ${run.requestedBy.displayName}`, title: run.requestedBy.name }
	];
	return out.filter((f): f is Fact => !!f);
}

/** When the run started, or was queued, and how long it has run or took: the facts that change as time passes. */
export function timeFacts(run: Pick<Run, 'startedAt' | 'queuedAt' | 'endedAt'>, active: boolean, now: number): Fact[] {
	return run.startedAt
		? [
				{ text: formatAgo(run.startedAt, now), title: `Started ${formatStamp(run.startedAt)}` },
				{ text: `${active ? 'running for ' : ''}${formatDuration(run.startedAt, run.endedAt, now)}`, live: active, title: active ? 'Running for' : 'Took' }
			]
		: [{ text: `queued ${formatAgo(run.queuedAt, now)}`, title: formatStamp(run.queuedAt) }];
}
