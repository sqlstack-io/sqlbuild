// What dagnet-ui's catalog list reads of SQLBuild's catalog page.

import type { CatalogListHost } from '@sqlstack/dagnet-ui/catalog/list-host';
import type { Resource } from '@sqlstack/ui-kit/list/resource';
import { formatStamp } from '@sqlstack/ui-kit/time';
import type { CatalogNode } from '$lib/api';
import { VOCABULARY } from '$lib/app-hosts';
import { KIND_TABS, kindTabLabel, kindTabOf, parseKindTab, shortRunId, type KindTab } from '$lib/build-area/labels';

export function catalogListHost(page: {
	url: URL;
	replaceUrl(url: URL): Promise<void>;
	/** The app's paths: the list puts each node's link through `to`, so `nodeHref` is an app path. */
	paths: { to(path: string): string; openRow(event: MouseEvent, path: string): void };
	now(): number;
	catalog: Resource<CatalogNode[]>;
	readOnly: boolean;
	linksNodes: boolean;
}): CatalogListHost<CatalogNode> {
	return {
		url: page.url,
		replaceUrl: page.replaceUrl,
		to: page.paths.to,
		openRow: page.paths.openRow,
		get now() {
			return page.now();
		},
		catalog: page.catalog,
		vocabulary: VOCABULARY,
		readOnly: page.readOnly,
		kindTabs: { ids: KIND_TABS, of: kindTabOf, label: (id: string) => kindTabLabel[id as KindTab], parse: parseKindTab },
		nodeHref: (key: string) => (page.linksNodes ? `/catalog/${key}` : null),
		built: (n: CatalogNode) =>
			n.lastBuild ? { at: n.lastBuild.builtAt, title: `${formatStamp(n.lastBuild.builtAt)} · ${n.lastBuild.runId ? `run ${shortRunId(n.lastBuild.runId)}` : `sqb run ${shortRunId(n.lastBuild.fingerprintRunId)}`}` } : null
	};
}
