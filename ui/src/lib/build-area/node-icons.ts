// Each node kind's icon, a Svelte component: kept apart from the labels, which the layout worker also reads.

import Database from '@lucide/svelte/icons/database';
import Download from '@lucide/svelte/icons/download';
import Eye from '@lucide/svelte/icons/eye';
import GitMerge from '@lucide/svelte/icons/git-merge';
import Layers from '@lucide/svelte/icons/layers';
import ChartGantt from '@lucide/svelte/icons/chart-gantt';
import Repeat from '@lucide/svelte/icons/repeat';
import Package from '@lucide/svelte/icons/package';
import SquareFunction from '@lucide/svelte/icons/square-function';
import TableProperties from '@lucide/svelte/icons/table-properties';
import Sprout from '@lucide/svelte/icons/sprout';
import Table2 from '@lucide/svelte/icons/table-2';

/** Icons by `nodeIconKey`. */
export const nodeIcon: Record<string, typeof Table2> = {
	source: Database,
	loader: Download,
	seed: Sprout,
	view: Eye,
	table: Table2,
	incremental: Layers,
	merge: GitMerge,
	delete_insert: Repeat,
	microbatch: ChartGantt,
	asset: Package,
	udf: SquareFunction,
	table_fn: TableProperties
};
