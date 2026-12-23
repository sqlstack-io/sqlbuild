// SQLBuild's part of what a plan can't run: the command without those nodes, a run's own blocks, and `sqb` in the fix.

import type { PlanCantRun, RunDetail } from '$lib/api';
import { fixText as sharedFixText, runCantRun as sharedRunCantRun, type RunNodeFacts } from '@sqlstack/dagnet-ui/cant-run';
import { buildCommand, parseCommand, selectorOf } from './command';

export { cantRunKeys, cantRunReason, cantRunRows, keyName, missingVariables, needsText, sinkBlocks, sinkLines, variablesText, willRunCount, type CantRunRow } from '@sqlstack/dagnet-ui/cant-run';

/** The binary the fix names, as `sqb dev`. */
export const BINARY = 'sqb';

/** The error code of a node that failed because a provider's secret was missing. */
const MISSING_SECRET_CODE = 'D012';

/** What runs couldn't run because providers were missing secrets, read by this product's error code. */
export const runCantRun = (nodes: RunNodeFacts[], runs: { id: string; statusReason: string | null }[]): PlanCantRun[] => sharedRunCantRun(nodes, runs, MISSING_SECRET_CODE);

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
