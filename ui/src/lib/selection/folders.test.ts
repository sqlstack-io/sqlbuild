import { describe, expect, it } from 'vitest';
import type { CatalogNode } from '$lib/api';
import { folderCatalogHref, folderSelections } from './folders';
import { withViewFields } from '$lib/build-area/status-fixtures';
import { overviewGroups } from '$lib/api/http-overview';

const node = (key: string, path: string, kind = 'table', group: string | null = null) => withViewFields(({ key, path, kind, group }) as unknown as CatalogNode);

describe('folder selections', () => {
	it('splits the Python branch on Overview without changing SQL or catalog folder links', () => {
		const nodes = [node('model:orders', 'sql/models/marts/core/orders.sql'), node('asset:feed', 'python/nodes/shop/ingest/feed.py', 'asset'), node('asset:export', 'python/nodes/shop/output/export.py', 'asset')];
		const { groups, byKey } = overviewGroups(nodes);
		expect(groups.map((g) => g.group)).toEqual(['marts', 'python/ingest', 'python/output']);
		expect(folderSelections(nodes, byKey).get('python/ingest')).toBe('path:python/nodes/shop/ingest');
		expect(folderSelections(nodes).get('python')).toBe('path:python/nodes/shop');
	});

	it('links to only the pooled nodes even when they share a folder', () => {
		const nodes = [node('model:orders', 'sql/models/marts/orders.sql'), { ...node('model:items', 'sql/models/marts/items.sql'), jobConcurrencyLimits: ['bulk'] }];
		const { by, byKey } = overviewGroups(nodes);
		expect(by).toBe('Job concurrency limits');
		expect(folderSelections(nodes, byKey).get('bulk')).toBe('items');
	});

	it('selects a folder by path when it holds exactly the group', () => {
		const out = folderSelections([
			node('model:orders', 'sql/models/marts/orders.sql'),
			node('source:shop', 'sql/models/marts/sources.yml', 'source'),
			node('model:stg_a', 'sql/models/staging/shop/stg_a.sql'),
			node('model:stg_b', 'sql/models/staging/crm/stg_b.sql')
		]);
		// A source in the folder isn't counted, so its path would select more: the nodes are named instead.
		expect(out.get('marts')).toBe('orders');
		expect(out.get('staging')).toBe('path:sql/models/staging');
	});

	it('names the nodes of a group no folder stands for', () => {
		const out = folderSelections([node('seed:codes', 'sql/seeds/codes.csv', 'seed'), node('model:top', 'sql/models/top.sql'), node('model:orders', 'sql/models/marts/orders.sql')]);
		expect(out.get('seeds')).toBe('codes');
		expect(out.get('models')).toBe('top');
	});

	it('names the nodes of a folder outside models/ and python/, which a path selector rejects', () => {
		const out = folderSelections([node('seed:codes', 'sql/seeds/lookups/codes.csv', 'seed'), node('seed:regions', 'sql/seeds/lookups/regions.csv', 'seed')]);
		expect(out.get('seeds')).toBe('codes regions');
	});

	it('names the nodes when another group shares the folder', () => {
		const out = folderSelections([node('model:orders', 'sql/models/marts/orders.sql'), node('model:legacy', 'sql/models/marts/legacy.sql', 'table', 'archive')]);
		expect(out.get('marts')).toBe('orders');
		expect(out.get('archive')).toBe('legacy');
	});

	it('links to the catalog with the selection', () => {
		expect(folderCatalogHref('path:sql/models/marts', 'marts')).toBe('/catalog?select=path%3Asql%2Fmodels%2Fmarts&buildGroup=marts');
	});
});
