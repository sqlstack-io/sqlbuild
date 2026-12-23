// What the Plan page's layout needs of the app beyond the page's state: the words and paths only the product knows.
import type { VerbSpec } from '../command';
import type { GroupPlanMember } from '../group-plan';
import type { SelectorIcons } from '../selector-suggest';
import type { PlanCapability } from './host';

export type PlanViewHost<V extends string, C extends string, P> = {
	/** The product's command, as a person types it. */
	binary: string;
	verbs: VerbSpec<V, C>[];
	/** The app shows a recording, whose command can't be typed. */
	demo: boolean;
	/** The target the command runs on, which Copy adds to it. */
	readonly target: string;
	/** An app path as the address to link to. */
	to(path: string): string;
	/** The app's own selector types' icons, for the list of suggestions. */
	icons?: SelectorIcons;
	/** A command the empty box shows as an example. */
	placeholder: string;
	/** What a variable's chip says where the person may not read its value. */
	withheldVariable: string;
	/** The command with the nodes of `keys` left out. */
	withoutNodes(command: string, keys: string[]): string;
	/** The nodes a group member's plan will run; null for a member that couldn't be planned. */
	memberWillRun(member: GroupPlanMember<P>): number | null;
};

/** The Run button as the page decides it; the app draws it behind its own permission gate. */
export type RunButton = {
	requires: PlanCapability;
	/** The plan can run as it stands. */
	ready: boolean;
	disabled: boolean;
	reason: string | undefined;
	hint: string | undefined;
	label: string | undefined;
	busy: boolean;
	onclick: () => void;
};
