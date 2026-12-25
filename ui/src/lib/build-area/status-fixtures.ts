// Test fixtures: a hand-built node with the status the server would give its fields, unless it
// already has one, and the view fields its listing would give it. Only tests import this; pages never
// work a status out.

import type { CatalogNode, NodeBuildStatus } from '$lib/api';
import { viewFields } from './labels';

/** `node` with the kind line, icon and folder a listing gives it (`viewFields`). */
export const withViewFields = (node: CatalogNode): CatalogNode => ({ ...node, ...viewFields({ ...node, materialization: node.materialization ?? null }) });

/** `node` with the server's status for its outcome, stale reasons and build. */
export function withServerStatus(listed: CatalogNode): CatalogNode {
	const node = withViewFields(listed);
	if (node.status) return node;
	const stale = node.stale ?? [];
	const status: NodeBuildStatus =
		node.kind === 'source'
			? 'source'
			: node.lastOutcome === 'failed'
				? 'failed'
				: stale.some((r) => r.reason === 'changed')
					? 'changed'
					: stale.some((r) => r.reason === 'behind')
						? 'behind'
						: node.lastBuild || node.lastOutcome
							? 'current'
							: 'not_built';
	return { ...node, status, statusAt: node.lastBuild?.builtAt ?? null };
}
