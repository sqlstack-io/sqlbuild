import type { components } from '$control/schema.d.ts';
import { toRunOutputLines } from '@sqlstack/dagnet-ui/output-wire';
import type { RunEvent, RunOutputFollow } from './types/operate';

export { LIVE_OUTPUT_ROWS, SEARCH_PARTS, outputLive, pageQuery, toNodeOutputIndex, toNodeOutputPage, toRunOutputLines, type NodeOutputAt } from '@sqlstack/dagnet-ui/output-wire';

type Wire = components['schemas'];

/** The lines a run's nodes logged with `ctx.log`, as events of the run; they come with its output, which needs `view.evidence`. */
export function toNodeLogEvents(wire: Wire['RunOutputIndex'], runId: string): RunEvent[] {
	return wire.logs.map((log, i) => ({
		id: `${runId}-log-${i + 1}`,
		storageId: 0,
		runId,
		producer: 'sqb',
		type: 'node_log',
		occurredAt: log.logged_at,
		level: log.level === 'error' ? 'error' : log.level === 'warning' ? 'warn' : 'info',
		invocationId: null,
		nodeKey: log.node_key,
		statementId: null,
		attempt: null,
		message: log.message
	}));
}

/** What one follow read gives: the lines (the newest, or those since the last read), the run's `ctx.log` lines, and its last line. */
export function followedOutput(page: Wire['OutputPage'], index: Wire['RunOutputIndex'], runId: string, replaced: boolean): RunOutputFollow {
	const lines = replaced ? toRunOutputLines(page, index) : toRunOutputLines(page, { ...index, nodes: [] });
	return { lines, logs: toNodeLogEvents(index, runId), last: Math.max(page.to - 1, 0), replaced };
}
