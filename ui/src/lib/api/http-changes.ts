import { toSnapshotChanges as sharedChanges } from '@sqlstack/dagnet-ui/changes';
import type { components } from '$control/schema.d.ts';
import type { SnapshotChange } from './types/build';
import type { NodeKind, Run } from './types/operate';

type Wire = components['schemas'];

const NODE_KINDS: Record<string, NodeKind> = { seed: 'seed', source: 'source', asset: 'asset', loader: 'loader', udf: 'udf', table_fn: 'table_fn' };

/**
 * Publications newest first, as the change feed shows them: the nodes and roles each changed, what
 * changed in each changed node, and its environment. Each deploy's runs are the listed runs pinned
 * to its snapshot, oldest first.
 */
export function toSnapshotChanges(wire: Wire['PublishedSnapshot'][], runs: Run[]): SnapshotChange[] {
	return sharedChanges(wire, runs, {
		kindOf: (prefix) => NODE_KINDS[prefix] ?? null,
		environmentDetail: 'Dependencies or the sqb version changed'
	});
}
