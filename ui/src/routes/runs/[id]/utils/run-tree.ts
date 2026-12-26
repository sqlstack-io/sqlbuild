// SQLBuild's run tree (@sqlstack/dagnet-ui/run-tree/run-tree.ts): folders by the Catalog's grouping, `path:` selectors by
// its project layout, and what a clone or janitor run did to a node.

import type { CatalogNode, Run, RunNode } from '$lib/api';
import { folderOf } from '@sqlstack/dagnet-ui/lineage/catalog-graph';
import { nodeActionLabel } from '$lib/operate/labels';
import { to } from '$lib/paths';
import { canSelectByPath } from '$lib/project-layout';
import * as tree from '@sqlstack/dagnet-ui/run-tree/run-tree';
import type { RunTreeViewHost } from '@sqlstack/dagnet-ui/run-tree/run-tree-view';
import { rowsText } from './events';

export {
	FOLDERLESS_BELOW,
	HELD_FOLD,
	NEXT_FOLD,
	QUEUED_FOLD,
	ROW_STATES,
	STATE_WORD,
	UPSTREAM_FOLD,
	attentionKeys,
	countsText,
	keysUnder,
	narrowedKeys,
	prepLineId,
	queueNote,
	queueParts,
	stateNamed,
	stateOfNode,
	timesOf,
	visibleRows,
	type Narrowing,
	type NodelessJobs,
	type QueueFold,
	type RowCounts,
	type RowState,
	type TreeView
} from '@sqlstack/dagnet-ui/run-tree/run-tree';

export type TreeRow = tree.TreeRow<Run, RunNode>;
export type VisibleRow = tree.VisibleRow<Run, RunNode>;

const HOST: tree.RunTreeHost<CatalogNode> = { folderOf, canSelectByPath };

/** What a clone or janitor run did to a node. */
const did = (n: RunNode) => (n.action ? nodeActionLabel[n.action] : null);

/** What SQLBuild adds to the run tree and the flat timeline: its links, what a run did to a node, and a building node's rows so far. */
export const TREE_VIEW: RunTreeViewHost<RunNode> = { to, did, soFar: rowsText, nameKey: 'sqlbuild.run.treeName' };

/** What a node with no bar says in its place; a clone or janitor run's node says what the run did to it. */
export const nodeNote = (n: RunNode, cause: string | null, live: boolean): string => tree.nodeNote(n, cause, live, did(n));

/** A job's rows under its job row, and a single job's run without one. */
export const jobTree = (runId: string, nodes: readonly RunNode[], catalog: ReadonlyMap<string, CatalogNode>): TreeRow[] => tree.jobTree(runId, nodes, catalog, HOST);

/** The group run's tree: one row per member job. */
export const runTree = (members: readonly Run[], nodes: readonly RunNode[], catalog: ReadonlyMap<string, CatalogNode>): TreeRow[] => tree.runTree(members, nodes, catalog, HOST);
