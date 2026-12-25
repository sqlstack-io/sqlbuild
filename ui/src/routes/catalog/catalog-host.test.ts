import CatalogList from '@sqlstack/dagnet-ui/catalog/catalog-list.svelte';
import { useSelectionHost, type SelectionHost } from '@sqlstack/dagnet-ui/selection/host';
import { appPaths } from '@sqlstack/dagnet-ui/shell/paths';
import { createRawSnippet } from 'svelte';
import { render } from 'svelte/server';
import { expect, it } from 'vitest';
import type { CatalogNode } from '$lib/api';
import { withViewFields } from '$lib/build-area/status-fixtures';
import { catalogListHost } from './catalog-host';

const node = (key: string, path: string, kind: string) => withViewFields({ key, path, kind, group: null, lastBuild: null } as unknown as CatalogNode);

const paths = appPaths('/demo', () => {});
// A read-only selection with no location, as the static demo has.
useSelectionHost({ url: new URL('http://demo.test/demo/catalog'), scope: null, readOnly: true, recentKey: 'test.recent', supports: () => false, canLaunch: false, launchRefusal: () => null, cli: 'sqb', to: paths.to } as unknown as SelectionHost);

it('links each node once under the path the app is served from, as the static demo is', () => {
	const nodes = [node('loader:catalogue__brands', 'python/loaders/catalogue/brands.py', 'loader'), node('model:stg_orders', 'sql/models/staging/stg_orders.sql', 'table')];
	const host = catalogListHost({
		url: new URL('http://demo.test/demo/catalog'),
		replaceUrl: async () => {},
		paths,
		now: () => Date.parse('2026-12-25T12:00:00Z'),
		catalog: { data: nodes, error: null, loading: false } as never,
		readOnly: true,
		linksNodes: true
	});
	const { body } = render(CatalogList, { props: { host, topbar: createRawSnippet(() => ({ render: () => '<span></span>' })) } });
	const links = [...body.matchAll(/href="([^"]*\/catalog\/[^"]*)"/g)].map((m) => m[1]);
	expect(links).toEqual(['/demo/catalog/loader:catalogue__brands', '/demo/catalog/model:stg_orders']);
});
