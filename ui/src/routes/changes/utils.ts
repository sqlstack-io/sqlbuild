// Pure helpers for the Changes page.

import type { NodeChange } from '@sqlstack/dagnet-ui/changes';

/**
 * A changed node's page: its catalog detail, or the lineage graph when the server has no detail read.
 * Only nodes in the graph have either, so an audit or test changed has no page.
 */
export function nodeHref(change: NodeChange, catalogDetail: boolean): string | null {
	const graphNode = change.kind !== null || change.key.startsWith('model:') || !change.key.includes(':');
	if (change.op === 'removed' || !graphNode) return null;
	if (catalogDetail) return `/catalog/${change.key}${change.op === 'changed' ? '?tab=drift' : ''}`;
	return `/lineage?focus=${encodeURIComponent(change.key)}`;
}
