// What the words of the run log's filter (lib/shared/run-log/log-query.ts) mean in SQLBuild: a row's kind and
// outcome, and the quick filters the header's figures, the Errors chip and the Pick chips write. Pure.

import type { NodeAction } from '$lib/api';
import { nodeActionLabel } from '$lib/operate/labels';
import type { QuickFilter } from '$lib/shared/run-log/log-query';
import type { LogEntry } from './events';

export { describeQuery, holdsText, isError, toggleText, type QuickFilter } from '$lib/shared/run-log/log-query';

/** What a row is, for `kind:`: a node's outcome, an audit, a query, the run's own steps, a node's log line, or printed output. */
export type LogKind = 'node' | 'audit' | 'query' | 'run' | 'log' | 'output';

export function kindOf(e: LogEntry): LogKind {
	if (e.category === 'output') return 'output';
	if (e.category === 'checks') return 'audit';
	if (e.category === 'queries') return 'query';
	if (e.category === 'nodes') return e.tag?.text === 'log' ? 'log' : 'node';
	return 'run';
}

const NODE_OUTCOME: Record<string, string> = { success: 'built', warn: 'built', failed: 'failed', skipped: 'skipped', cancelled: 'cancelled', not_run: 'not-run', running: 'building', pending: 'waiting' };

/** The `outcome:` word for what a clone or janitor run did to a node: `copied`, `recreated-view`, `archived`… */
export const actionOutcome = (action: NodeAction) => action.replaceAll('_', '-');

/** What a clone or janitor run can do to a node that succeeds; a clone's missing in origin and origin input older are warnings. */
export const DONE_ACTIONS: readonly NodeAction[] = ['cloned', 'copied', 'recreated_view', 'recreated_function', 'archived', 'deleted', 'dropped', 'recorded', 'pruned'];

/**
 * How a row ended, for `outcome:`: a node built, failed, skipped…, or what a clone or janitor run did to it (copied,
 * archived…); an audit passed, warned or failed; a query failed.
 */
export function outcomeOf(e: LogEntry): string | null {
	if (e.outcome) return e.outcome;
	if (!e.node) return null;
	const { status, action } = e.node;
	if (action && (status === 'success' || status === 'warn')) return actionOutcome(action);
	return NODE_OUTCOME[status] ?? null;
}

/** The values `outcome:` takes, in the order the box suggests them. */
export const OUTCOMES = ['built', 'failed', 'skipped', 'cancelled', 'not-run', 'building', 'waiting', 'passed', 'warned', ...[...DONE_ACTIONS, ...(['missing_in_origin', 'stale_input'] satisfies NodeAction[])].map(actionOutcome)];

/** The run page's quick filters, by what they show; the header's figures and the Pick chips read these. */
export const QUICK = {
	errors: { text: 'level:error', label: 'errors' },
	warnings: { text: 'level:warn', label: 'warnings' },
	info: { text: 'level:info', label: 'info' },
	debug: { text: 'level:debug', label: 'debug' },
	auditsFailed: { text: 'kind:audit outcome:failed', label: 'failed audits' },
	auditsNotRun: { text: 'kind:audit outcome:not-run', label: 'audits not run' },
	failed: { text: 'kind:node outcome:failed', label: 'failed nodes' },
	built: { text: 'outcome:built', label: 'built' },
	skipped: { text: 'outcome:skipped', label: 'skipped' },
	notRun: { text: 'kind:node outcome:not-run,cancelled', label: 'not run' },
	running: { text: 'outcome:building', label: 'building' },
	waiting: { text: 'outcome:waiting', label: 'waiting' },
	unfinished: { text: 'outcome:failed,cancelled,not-run', label: "what didn't succeed" }
} satisfies Record<string, QuickFilter>;

/** The filter a clone or janitor run's figure for an action sets, such as `outcome:copied`. */
export const actionFilter = (action: NodeAction): QuickFilter => ({ text: `outcome:${actionOutcome(action)}`, label: nodeActionLabel[action] ?? actionOutcome(action) });

export const QUICK_LIST: QuickFilter[] = [...Object.values(QUICK), ...DONE_ACTIONS.map(actionFilter)];
