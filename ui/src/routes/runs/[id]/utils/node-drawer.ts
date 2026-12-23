// SQLBuild's node panel (@sqlstack/dagnet-ui/run-drawers/node-drawer.svelte): its links, clock, action words and output viewer.

import type { RunNode } from '$lib/api';
import type { NodeDrawerHost } from '@sqlstack/dagnet-ui/run-drawers/node-drawer';
import { app } from '$lib/state/app.svelte';
import { TREE_VIEW } from './run-tree';

export const NODE_DRAWER: NodeDrawerHost<RunNode> = {
	to: TREE_VIEW.to,
	now: () => app.now,
	did: TREE_VIEW.did,
	outputHref: (runId, nodeKey) => (app.client.supports('getNodeOutputIndex') ? TREE_VIEW.to(`/runs/${runId}/output/${nodeKey}`) : null)
};
