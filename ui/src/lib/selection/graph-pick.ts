// One click rule for every graph: a plain click opens a node's details; Cmd or Ctrl and click picks it into
// the selection bar's draft, which selects nothing until added, so the graph stays whole while picking.

import { selectorOf } from '$lib/run/command';
import type { SelectionState } from '@sqlstack/dagnet-ui/selection/state.svelte';

/**
 * The keys that add to the graph's own selection of cards. Cmd and Ctrl stay among them although they pick
 * into the bar, so a pick leaves the card being inspected selected; the pick then unselects the picked card.
 */
export const MULTI_SELECT_KEY = ['Shift', 'Meta', 'Control'];

/** Whether a click picks into the bar: Cmd or Ctrl held. */
export const picks = (event: MouseEvent | TouchEvent): boolean => 'metaKey' in event && (event.metaKey || event.ctrlKey);

/** Picks the node, or a group's member job, into the bar's draft or takes it out on Cmd or Ctrl and click; false for any other click. */
export function pickNode(selection: Pick<SelectionState, 'toggleDraft'>, pick: { node?: string; member?: string }, event: MouseEvent | TouchEvent): boolean {
	const term = pick.node ? selectorOf(pick.node) : pick.member ? `job:${pick.member}` : null;
	if (!term || !picks(event)) return false;
	selection.toggleDraft(term);
	return true;
}
