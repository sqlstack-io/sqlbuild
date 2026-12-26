// SQLBuild's summaries of change-feed entries: its nouns for each kind, over dagnet-ui's grouping. Pure.

import { nodeChangeGroups as sharedNodeChangeGroups, type NodeChange, type NodeChangeGroup } from '@sqlstack/dagnet-ui/changes';
import { groupedCount, nodeNoun } from '$lib/format/plural';

/** A deploy's node changes counted by change and kind, largest first, e.g. 252 added models; a key without a kind is a model's. */
export const nodeChangeGroups = (nodes: readonly NodeChange[]): NodeChangeGroup[] => sharedNodeChangeGroups(nodes, nodeNoun, 'model');

/** One line on a deploy's node changes: the first few keys, or the largest groups when there are many. */
export function nodeChangeLine(nodes: readonly NodeChange[]): string {
	if (!nodes.length) return 'No node changes';
	if (nodes.length <= 3) return nodes.map((n) => `${n.op} ${n.key}`).join(' · ');
	const groups = nodeChangeGroups(nodes);
	const shown = groups.slice(0, 3).map((g) => `${g.op} ${groupedCount(g.count)} ${g.noun}`);
	return groups.length > 3 ? `${shown.join(' · ')} · ${groups.length - 3} more kinds` : shown.join(' · ');
}
