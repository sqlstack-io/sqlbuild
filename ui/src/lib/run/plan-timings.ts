import type { PlanDocument, PlanTimings } from '$lib/api';
import { plural } from '$lib/format/plural';
import { formatAgo } from '@sqlstack/ui-kit/time';

/** Where the plan ran and from what, with the nodes it planned and, for a kept plan, when it was made. */
export function timingFootnote(plan: PlanDocument, timings: PlanTimings, now: number): string {
	const from = timings.planned_from === 'live' ? 'On the location, live from the warehouse' : 'On the location, from the synced warehouse state';
	const reused = timings.reused_from ? ` · the location's plan from ${formatAgo(timings.reused_from, now)}; Plan again for a new one` : '';
	return `${from} · ${plural(plan.selected_count, 'node')}${reused}`;
}
