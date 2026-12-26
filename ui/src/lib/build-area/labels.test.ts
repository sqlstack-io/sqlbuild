import { describe, expect, it } from 'vitest';
import type { NodeKind } from '$lib/api';
import { viewFields } from './labels';

const folder = (kind: NodeKind, path: string) => viewFields({ kind, materialization: null, path }).folder;

describe('node folders', () => {
	it('groups models below sql/models, other SQL below sql, and Python below python/nodes', () => {
		expect([
			folder('table', 'sql/models/marts/core/dim_orders.sql'),
			folder('table', 'sql/models/orders.sql'),
			folder('source', 'sql/sources/shop.yml'),
			folder('seed', 'sql/seeds/countries.csv'),
			folder('seed', 'sql/seeds/geo/regions.csv'),
			folder('udf', 'sql/functions/clean.sql'),
			folder('udf', 'sql/models/staging/_sqlbuild/functions/to_cents.sql'),
			folder('asset', 'python/nodes/exports/export_csv.py'),
			folder('asset', 'python/nodes/score.py')
		]).toEqual(['marts/core', 'models', 'sources/shop', 'seeds', 'seeds/geo', 'functions', 'staging/_sqlbuild/functions', 'python/exports', 'python']);
	});
});
