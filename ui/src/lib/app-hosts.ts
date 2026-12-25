// What dagnet-ui's views read of SQLBuild, set once as the app starts: the selection bar's reads and launches, and
// what graph cards draw by.
import { goto } from '$app/navigation';
import { page } from '$app/state';
import { setGraphHost } from '@sqlstack/dagnet-ui/lineage/graph-host';
import { useLayoutWorker } from '@sqlstack/dagnet-ui/lineage/graph-flow.svelte';
import LayoutWorker from '@sqlstack/dagnet-ui/lineage/layout.worker?worker';
import { useSelectionHost, type SelectionHost } from '@sqlstack/dagnet-ui/selection/host';
import type { SelectionVocabulary } from '@sqlstack/dagnet-ui/selection/types';
import { DEMO } from '$lib/api';
import { nodeIcon } from '$lib/build-area/node-icons';
import { SELECTOR_ICONS } from '$lib/components/selection/selector-icons';
import { to } from '$lib/paths';
import { selectionHref } from '$lib/run/command';
import { SELECTORS } from '$lib/selection/suggest';
import { app } from '$lib/state/app.svelte';
import Table2 from '@lucide/svelte/icons/table-2';

/** SQLBuild's node icons, by `CatalogNode.icon`. */
export const NODE_ICONS = { default: Table2, ...nodeIcon };

/** Sets the hosts dagnet-ui's views read; call it while the root layout starts. */
export function useAppHosts() {
	setGraphHost({
		get now() {
			return app.now;
		},
		to,
		icons: NODE_ICONS
	});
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
