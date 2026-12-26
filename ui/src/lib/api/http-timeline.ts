import { timelineOf as timelineOver } from '@sqlstack/dagnet-ui/timeline';
import type { components } from '$control/schema.d.ts';
import { toRuns } from './http-runs';
import type { Timeline } from './types/operate';

type Wire = components['schemas'];

export type TimelineReads = {
	runs: Wire['RunRecord'][];
	jobs: Wire['JobRecord'][];
	triggers: Wire['TriggerRecord'][];
	ticks: Wire['TickRecord'][];
};

/** Top-level job runs overlapping the window, each running schedule's next due tick, and ticks an existing run covered; the caller adds the runs its reads couldn't read. */
export function timelineOf(reads: TimelineReads, locationId: string, window: { since: string; until: string }, now: number): Omit<Timeline, 'unreadable'> {
	return timelineOver({ ...reads, runs: toRuns(reads.runs, locationId) }, window, now);
}
