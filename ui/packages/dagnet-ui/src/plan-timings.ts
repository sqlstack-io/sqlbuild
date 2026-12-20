// Where a plan's time went, for the plan page's "Planned in 10.6 s" popover. Pure.

import { formatAgo } from '@sqlstack/ui-kit/time';

/** How long one plan took: steps in pipeline order with `Other` last, and what it read. */
export type PlanTimings = {
	total_seconds: number;
	steps: { name: string; seconds: number }[];
	/** `synced_state` for a location preview over the synced warehouse state; `live` when it read the warehouse. */
	planned_from: string;
	/** When the plan the location kept, and answered with again, was made; absent for a new plan. */
	reused_from?: string | null;
};

export type TimingRow = { name: string; seconds: string; share: number; percent: string };

/** Seconds as the popover shows them: one decimal. */
export const seconds = (s: number) => s.toFixed(1);

/** The steps, longest first with `Other` last, each with its share of the total. */
export function timingRows(timings: PlanTimings): TimingRow[] {
	const total = timings.total_seconds || timings.steps.reduce((n, s) => n + s.seconds, 0);
	const other = timings.steps.filter((s) => s.name === 'Other');
	const steps = [...timings.steps.filter((s) => s.name !== 'Other').sort((a, b) => b.seconds - a.seconds), ...other];
	return steps.map((s) => {
		const share = total > 0 ? Math.min(1, s.seconds / total) : 0;
		return { name: s.name, seconds: seconds(s.seconds), share, percent: `${Math.round(share * 100)}%` };
	});
}

/** The popover's label: how long planning took, or how old the kept plan the location answered with is. */
export function timingTitle(timings: PlanTimings, now: number): string {
	return timings.reused_from ? `Reused plan from ${formatAgo(timings.reused_from, now)}` : `Planned in ${seconds(timings.total_seconds)} s`;
}
