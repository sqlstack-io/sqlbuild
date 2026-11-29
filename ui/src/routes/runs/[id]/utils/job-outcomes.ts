import type { RunStatus } from '$lib/api';

/** A job group's members by outcome, problems first, adding up to every job: "21 jobs: 9 failed · 12 succeeded". */
export const JOB_OUTCOMES: { text: string; of: readonly RunStatus[]; tone?: 'err' | 'run' | 'muted' }[] = [
	{ text: 'failed', of: ['failed', 'presumed_failed'], tone: 'err' },
	{ text: 'running', of: ['launched', 'running', 'unresponsive'], tone: 'run' },
	{ text: 'queued', of: ['queued'], tone: 'muted' },
	{ text: 'cancelled', of: ['cancelled'], tone: 'muted' },
	{ text: 'skipped', of: ['skipped'], tone: 'muted' },
	{ text: 'succeeded', of: ['success', 'warn'] }
];

/** The outcome a member run's status counts under. */
export const jobOutcome = (status: RunStatus): string | null => JOB_OUTCOMES.find((o) => o.of.includes(status))?.text ?? null;
