// Effective warehouses in words: which command group or job each is for, and where it was set. Pure.

import type { EffectiveWarehouse } from '$lib/api';

const GROUP_LABEL: Record<string, string> = { build: 'Build', query: 'Query', sync: 'Sync' };

/** e.g. "Build", "Sync", or "Job nightly_orders" for a job's own warehouse. */
export const warehouseFor = (w: EffectiveWarehouse) => (w.job ? `Job ${w.job}` : (GROUP_LABEL[w.group] ?? w.group));

const variables = (w: EffectiveWarehouse) => `${w.environment.length > 1 ? 'environment variables' : 'environment variable'} ${w.environment.join(', ')}`;

/** Where it was set, e.g. "environment variable SNOWFLAKE_WAREHOUSE, in the connection" or "the target's build setting". */
export function originWords(w: EffectiveWarehouse): string {
	switch (w.origin) {
		case 'target':
			return w.environment.length ? `${variables(w)}, in the target's ${w.group} setting` : `the target's ${w.group} setting`;
		case 'connection':
			return w.environment.length ? `${variables(w)}, in the connection` : 'the connection';
		case 'job':
			return 'the job';
		case 'request':
			return '--warehouse on the run';
		case 'default':
			return 'the user’s default in the warehouse';
	}
}

/** The whole target's build warehouse when its value comes from an environment variable, which only the host running the location can show. */
export const environmentBuild = (warehouses: readonly EffectiveWarehouse[]) => warehouses.find((w) => w.group === 'build' && !w.job && w.environment.length > 0) ?? null;
