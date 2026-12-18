import type { PriceSource, RunCostBreakdown, RunCostRow, RunCostStatus } from '$lib/api';

/** The resource type of the row carrying a collection's totals. */
export const TOTAL = '_total';

/** The help tip wherever figures read in credits, because the project set no credit price. */
export const CREDIT_PRICE_HINT = 'Set usd_per_credit under [cost] in sqlbuild_project.toml to see dollars.';

/** Adapters whose runs report query cost; the Overview's cost card and the Cost page show only for these. */
const COST_ADAPTERS: ReadonlySet<string> = new Set(['snowflake']);

/** Whether a location on `adapter` reports query cost. */
export const reportsCost = (adapter: string | null | undefined): boolean => !!adapter && COST_ADAPTERS.has(adapter);

/** Least complete first, so a group run shows the weakest of its job runs' collections. */
const STATUS_RANK: Record<RunCostStatus, number> = { none: 0, collection_failed: 1, unavailable: 2, pending: 3, partial: 4, complete: 5 };

const sumUsd = (a: number | null, b: number | null): number | null => (a == null || b == null ? null : a + b);

/** Totals from each collection's run row; resources and warehouses folded from the other rows. */
export function runCostOf(rows: RunCostRow[]): RunCostBreakdown {
	const runs = rows.filter((r) => r.resourceType === TOTAL);
	const parts = rows.filter((r) => r.resourceType !== TOTAL);
	const status: RunCostStatus = runs.length === 0 ? 'none' : runs.map((r) => r.status).reduce((worst, s) => (STATUS_RANK[s] < STATUS_RANK[worst] ? s : worst));
	const resources = new Map<string, RunCostBreakdown['resources'][number]>();
	const warehouses = new Map<string, RunCostBreakdown['warehouses'][number]>();
	for (const r of parts) {
		const nodeKey = r.nodeKey ?? r.resourceName;
		// Per server run: two jobs of a group run that build the same node each keep their own cost of it.
		const key = `${r.runId ?? ''} ${nodeKey}`;
		const resource = resources.get(key) ?? { runId: r.runId, nodeKey, credits: 0, usd: 0, priceSource: null, seconds: 0, queryCount: 0, bytesScanned: 0, warehouses: [] };
		resource.credits += r.credits;
		resource.usd = sumUsd(resource.usd, r.usd);
		resource.priceSource = combinedSource([resource.priceSource, r.priceSource]);
		resource.seconds += r.seconds;
		resource.queryCount += r.queryCount;
		resource.bytesScanned += r.bytesScanned;
		if (r.warehouseName && !resource.warehouses.includes(r.warehouseName)) resource.warehouses.push(r.warehouseName);
		resources.set(key, resource);
		const warehouseKey = `${r.warehouseName}|${r.warehouseSize}`;
		const warehouse = warehouses.get(warehouseKey) ?? { name: r.warehouseName, size: r.warehouseSize, credits: 0, usd: 0, priceSource: null, seconds: 0, queryCount: 0 };
		warehouse.credits += r.credits;
		warehouse.usd = sumUsd(warehouse.usd, r.usd);
		warehouse.priceSource = combinedSource([warehouse.priceSource, r.priceSource]);
		warehouse.seconds += r.seconds;
		warehouse.queryCount += r.queryCount;
		warehouses.set(warehouseKey, warehouse);
	}
	const byCost = <T extends { credits: number }>(a: T, b: T) => b.credits - a.credits;
	return {
		status,
		credits: runs.reduce((total, r) => total + r.credits, 0),
		usd: runs.length === 0 ? null : runs.map((r) => r.usd).reduce(sumUsd),
		priceSource: combinedSource(runs.map((r) => r.priceSource)),
		seconds: runs.reduce((total, r) => total + r.seconds, 0),
		queryCount: runs.reduce((total, r) => total + r.queryCount, 0),
		statementsExpected: runs.reduce((total, r) => total + r.statementsExpected, 0),
		statementsObserved: runs.reduce((total, r) => total + r.statementsObserved, 0),
		resources: [...resources.values()].sort(byCost),
		warehouses: [...warehouses.values()].sort(byCost)
	};
}

/** What some of a run's resources cost together, such as those a narrowing shows; dollars only when each has them. */
export function costOf(resources: readonly RunCostBreakdown['resources'][number][]): { credits: number; usd: number | null; priceSource: PriceSource | null } {
	return {
		credits: resources.reduce((total, r) => total + r.credits, 0),
		usd: resources.length === 0 ? 0 : resources.map((r) => r.usd).reduce(sumUsd),
		priceSource: combinedSource(resources.map((r) => r.priceSource))
	};
}

/** Where a price per credit came from, as a tooltip says it. */
export const PRICE_SOURCE_TEXT: Record<PriceSource, string> = {
	config: "the project's usd_per_credit",
	rate_sheet: "the account's Snowflake rate sheet",
	list_price: "Snowflake's list price for the account's region (an estimate)",
	mixed: 'several prices'
};

/** A price's source as a short label beside it. */
export const PRICE_SOURCE_LABEL: Record<PriceSource, string> = { config: 'Project price', rate_sheet: 'Rate sheet', list_price: 'List price', mixed: 'Several prices' };

/** A list price is an estimate, so its dollars say so. */
export const isEstimate = (source: PriceSource | null | undefined) => source === 'list_price';

/** One source for several: theirs when they agree, the list price when any is one, else `mixed`. */
export function combinedSource(sources: Iterable<PriceSource | null>): PriceSource | null {
	const set = new Set([...sources].filter((s): s is PriceSource => s !== null));
	if (set.size <= 1) return set.values().next().value ?? null;
	return set.has('list_price') ? 'list_price' : 'mixed';
}

/** A cost figure's tooltip: its credits and the price that made them dollars, with its source. */
export function costTitle(cost: { credits: number; usd: number | null; priceSource?: PriceSource | null }): string | undefined {
	if (cost.usd == null || !cost.credits) return undefined;
	const source = cost.priceSource ? ` (${PRICE_SOURCE_TEXT[cost.priceSource]})` : '';
	return `${cost.credits.toFixed(3)} credits × $${(cost.usd / cost.credits).toFixed(2)} per credit${source}`;
}

/** Dollars when credits have a price, marked `est.` for a list price; otherwise credits, so no price is ever guessed. */
export function formatQueryCost(cost: { credits: number; usd: number | null; priceSource?: PriceSource | null }): string {
	if (cost.usd != null) return `${cost.usd < 0.01 && cost.usd > 0 ? '< $0.01' : `$${cost.usd.toFixed(2)}`}${isEstimate(cost.priceSource) ? ' est.' : ''}`;
	return `${cost.credits < 0.001 && cost.credits > 0 ? '< 0.001' : cost.credits.toFixed(3)} credits`;
}

/** What the run's cost figure says; missing data never reads as $0. */
export function costSummary(cost: RunCostBreakdown): { text: string; note: string | null } {
	switch (cost.status) {
		case 'none':
			return { text: 'No cost yet', note: null };
		case 'pending':
			return { text: 'Cost pending', note: 'The warehouse has not reported this run\'s queries yet.' };
		case 'collection_failed':
			return { text: 'Cost unavailable', note: 'Reading the warehouse query history failed; a later run retries.' };
		case 'unavailable':
			return { text: 'Cost unavailable', note: null };
		case 'partial':
			// Every statement can be seen while the warehouse still left out some of their details.
			return {
				text: formatQueryCost(cost),
				note: cost.statementsObserved < cost.statementsExpected ? `Partial: ${cost.statementsObserved} of ${cost.statementsExpected} statements` : 'Partial: the warehouse left out some query details'
			};
		case 'complete':
			return { text: formatQueryCost(cost), note: null };
	}
}
