// What the plan browser (plan-browser.svelte) takes of the app whose plans it shows.

import type { PlanCantRun } from './cant-run';
import type { CommonPlanSection, PlanEntry, PlanSummary } from './plan';
import type { PlanIndex, PlanRow } from './plan-index';

/** A plan the browser shows: what the index reads, and the nodes missing secrets stop. */
export type BrowsedPlan<S extends string> = PlanSummary<S | CommonPlanSection> & { cant_run?: PlanCantRun[] };

/** One page of a section's rows as the server sends it: `total` rows match the name asked for. */
export type BrowsedPage = { total: number; rows: unknown[] };

/** `S` names the app's sections, `G` its groups, `P` its plans, `E` their entries, `D` a diff read on demand and `Pg` a page of rows. */
export type PlanBrowserHost<S extends string, G extends string, P extends BrowsedPlan<S>, E extends PlanEntry, D, Pg extends BrowsedPage> = {
	/** The app's command, for the fix a missing secret needs. */
	binary: string;
	/** The app's link builder. */
	to: (path: string) => string;
	index: Pick<PlanIndex<S, G, P, E, D>, 'planGroups' | 'planSectionCounts' | 'planTotals' | 'wontGroups' | 'listed'>;
	/** `plan` without its loaded rows: the start of a name-filtered view of it. */
	withoutRows: (plan: P) => P;
	/** `plan` with a page of a section's rows added. */
	mergePage: (plan: P, section: S | CommonPlanSection, page: Pg) => P;
	/** Steps on nodes the totals already count, and the group that shows their number when it has no nodes of its own. */
	steps?: { group: G; count: (plan: P) => number };
	/** Where a row's name links to; null for a row that links nowhere. */
	rowLink: (row: PlanRow) => string | null;
};
