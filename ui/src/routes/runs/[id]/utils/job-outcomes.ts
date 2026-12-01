import type { Run, RunNode, RunStatus } from '$lib/api';
import { latestAttempts } from './members';

/**
 * A job group's members by outcome, problems first, adding up to every job. A member that failed with no
 * failure of its own, only nodes skipped for an upstream failure in another job, is blocked, not failed.
 */
export const JOB_OUTCOMES: { text: string; of: readonly RunStatus[]; tone?: 'err' | 'run' | 'muted'; live?: boolean }[] = [
	{ text: 'failed', of: ['failed', 'presumed_failed'], tone: 'err' },
	{ text: 'blocked', of: ['blocked'], tone: 'muted' },
	{ text: 'running', of: ['launched', 'running', 'unresponsive'], tone: 'run', live: true },
	{ text: 'queued', of: ['queued'], tone: 'muted', live: true },
	{ text: 'cancelled', of: ['cancelled'], tone: 'muted' },
	{ text: 'skipped', of: ['skipped'], tone: 'muted' },
	{ text: 'succeeded', of: ['success', 'warn'] }
];

/** Each member run's outcome by run ID, `blocked` told apart from `failed` by the member's own nodes. */
export function memberOutcomes(members: readonly Run[], nodes: readonly RunNode[]): Map<string, string> {
	const own = new Map<string, { failed: number; skipped: number }>();
	for (const n of nodes) {
		if (n.status !== 'failed' && n.status !== 'skipped') continue;
		const c = own.get(n.runId) ?? { failed: 0, skipped: 0 };
		c[n.status]++;
		own.set(n.runId, c);
	}
	const out = new Map<string, string>();
	// A retried job counts once, by its latest attempt.
	for (const m of latestAttempts(members)) {
		const text = JOB_OUTCOMES.find((o) => o.of.includes(m.status))?.text;
		if (!text) continue;
		const c = own.get(m.id);
		out.set(m.id, text === 'failed' && c && !c.failed && c.skipped ? 'blocked' : text);
	}
	return out;
}
