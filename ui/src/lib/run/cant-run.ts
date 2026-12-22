// SQLBuild's part of what a plan can't run: the command without those nodes, a run's own blocks, and `sqb` in the fix.

import type { PlanCantRun, RunDetail } from '$lib/api';
import { fixText as sharedFixText, runCantRun } from '$lib/shared/cant-run';
import { buildCommand, parseCommand, selectorOf } from './command';

export { cantRunKeys, cantRunReason, cantRunRows, keyName, missingVariables, needsText, runCantRun, sinkBlocks, sinkLines, variablesText, willRunCount, type CantRunRow } from '$lib/shared/cant-run';

/** The binary the fix names, as `sqb dev`. */
export const BINARY = 'sqb';

/** How to fix it at the location, in `sqb`'s words. */
export const fixText = (entry: PlanCantRun, then: string): string => sharedFixText(entry, then, BINARY);

/** The command with `keys` added to its `--exclude`, each once. */
export function withoutNodes(text: string, keys: string[]): string {
	const parts = parseCommand(text);
	const exclude = [...parts.exclude];
	for (const selector of keys.map(selectorOf)) if (!exclude.includes(selector)) exclude.push(selector);
	return buildCommand({ ...parts, exclude });
}

/** The run page's Couldn't run blocks: its nodes, with the status reasons of the run and, for a group, its job runs. */
export const runDetailCantRun = (detail: Pick<RunDetail, 'run' | 'children' | 'nodes'>) => runCantRun(detail.nodes, [detail.run, ...detail.children]);
