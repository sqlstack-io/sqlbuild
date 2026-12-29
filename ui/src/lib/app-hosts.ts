// What dagnet-ui's views read of SQLBuild, set once as the app starts: the selection bar's reads and launches, and
// what graph cards draw by.
import { goto } from '$app/navigation';
import { page } from '$app/state';
import { setGraphHost } from '@sqlstack/dagnet-ui/lineage/graph-host';
import { setPageRefreshHost } from '@sqlstack/dagnet-ui/page-refresh';
import { useLayoutWorker } from '@sqlstack/dagnet-ui/lineage/graph-flow.svelte';
import LayoutWorker from '@sqlstack/dagnet-ui/lineage/layout.worker?worker';
import { useSelectionHost, type SelectionHost } from '@sqlstack/dagnet-ui/selection/host';
import type { SelectionVocabulary } from '@sqlstack/dagnet-ui/selection/types';
import { DEMO } from '$lib/api';
import type { CatalogVocabulary } from '@sqlstack/dagnet-ui/catalog/vocabulary';
import { NODE_KINDS, nodeKindPlural } from '$lib/build-area/labels';
import { nodeIcon } from '$lib/build-area/node-icons';
import { canSelectByPath, dirOfFolder } from '$lib/project-layout';
import { SELECTOR_ICONS } from '$lib/components/selection/selector-icons';
import { nodeFields } from '@sqlstack/dagnet-ui/lineage/node-fields.svelte';
import { to } from '$lib/paths';
import { selectionHref, selectorOf } from '$lib/run/command';
import { SELECTORS } from '$lib/selection/suggest';
import { app } from '$lib/state/app.svelte';
import Table2 from '@lucide/svelte/icons/table-2';

/** SQLBuild's node icons, by `CatalogNode.icon`. */
export const NODE_ICONS = { default: Table2, ...nodeIcon };

/** Whether job graphs draw folders, kept with the person's preferences. */
export const JOB_GRAPH_FOLDERS = {
	get on() {
		return app.jobGraphFolders;
	},
	set: (on: boolean) => app.setJobGraphFolders(on)
};

/** How dagnet-ui's catalog views name, order, draw and select SQLBuild's nodes. */
export const VOCABULARY: CatalogVocabulary = {
	icons: NODE_ICONS,
	kindOrder: NODE_KINDS,
	kindPlural: (kind) => nodeKindPlural[kind as keyof typeof nodeKindPlural] ?? `${kind}s`,
	pathSelects: canSelectByPath,
	dirOfFolder,
	selectorOf
};

/** Sets the hosts dagnet-ui's views read; call it while the root layout starts. */
export function useAppHosts() {
	// A lineage card shows its status, checks and last build until the person picks other fields.
	nodeFields.setDefaults(['status', 'checks', 'lastBuilt']);
	setGraphHost({
		get now() {
			return app.now;
		},
		to,
		icons: VOCABULARY.icons
	});
	// What the open page reads again when live updates drop and the person clicks Reconnect in the top bar.
	setPageRefreshHost((refresh) => app.setPageRefresh(refresh));
	useLayoutWorker(() => new LayoutWorker());
	useSelectionHost({
		get url() {
			return page.url;
		},
		goto: (url, options) => goto(url, options),
		get scope() {
			return app.scope;
		},
		readOnly: DEMO,
		recentKey: 'sqlbuild.selection.recent',
		supports: (read) => app.client.supports(read),
		evaluateSelection: (scope, request) => app.client.evaluateSelection({ locationId: scope.locationId }, request),
		// The shared vocabulary indexes its lists by any name, which SQLBuild's type with `snapshotId` beside them can't state.
		selectionVocabulary: async (scope) => (await app.client.selectionVocabulary({ locationId: scope.locationId })) as unknown as SelectionVocabulary,
		suggestions: SELECTORS as unknown as SelectionHost['suggestions'],
		icons: SELECTOR_ICONS,
		cli: 'sqb',
		get canLaunch() {
			return app.client.supports('launchAdhocRun');
		},
		launchRefusal: () => (app.can('run.adhoc') ? null : 'Requires run.adhoc'),
		plan: (selection) => void goto(to(selectionHref(selection))),
		to
	});
}
