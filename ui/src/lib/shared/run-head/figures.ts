import { groupedCount, plural } from '@sqlstack/ui-kit/counts';
import { JOB_OUTCOMES } from '../run-tree/job-outcomes';

/**
 * One count on a run's summary line. `colour` fills its share of the bar, or is transparent when it takes none;
 * `on` says its filter is applied, and `toggle` applies it or takes it off.
 */
export type Fig = { key: string; n: number; word: string; tone?: 'err' | 'warn' | 'run' | 'muted'; colour: string; note?: string; on: boolean; toggle: () => void; title: string };
/** One line of the summary: how many jobs or nodes, the counts shown beside the bar, and every count for the bar and its title. */
export type FigLine = { total: number; figs: Fig[]; bar: Fig[] };
export const COLOUR = { err: 'var(--sb-error)', run: 'var(--sb-running)', ok: 'var(--sb-success)', muted: 'var(--sb-text-faint)', warn: 'var(--sb-warning)', none: 'transparent' };

const JOB_TITLES: Record<string, string> = {
	blocked: 'Show only the jobs held back by a node in another job, with no failure of their own',
	ready: 'Show only the jobs no upstream job holds back, next to start',
	'waiting on upstream': 'Show only the jobs waiting for the jobs they read from to finish',
	'waiting until a set time': 'Show only the jobs held on purpose until their not_before time'
};
/** The job counts that always show when they have jobs; the rest are in the bar and its title. */
export const JOB_LOUD = ['failed', 'blocked', 'running', 'ready', 'waiting until a set time', 'waiting on upstream', 'skipped', 'cancelled'];

/**
 * A group run's jobs by outcome, one count each. `outcomes` is each job's outcome, `readyRetries` the ready jobs that
 * retry a failed attempt, `workers` the jobs holding a worker now while the run goes, and `filter` the outcome the
 * tree is narrowed to.
 */
export function jobFigures(outcomes: ReadonlyMap<string, string>, readyRetries: number, workers: number | null, filter: string | null, setFilter: (outcome: string | null) => void): Fig[] {
	const counts = new Map<string, number>();
	for (const o of outcomes.values()) counts.set(o, (counts.get(o) ?? 0) + 1);
	return JOB_OUTCOMES.map((o): Fig => {
		const on = filter === o.text;
		return {
			key: o.text,
			n: counts.get(o.text) ?? 0,
			word: o.text,
			tone: o.tone,
			colour: o.text === 'failed' ? COLOUR.err : o.text === 'running' ? COLOUR.run : o.text === 'succeeded' ? COLOUR.ok : o.text === 'queued' || o.text === 'ready' || o.text === 'waiting on upstream' || o.text === 'waiting until a set time' ? COLOUR.none : COLOUR.muted,
			note: o.text === 'ready' && readyRetries ? `${readyRetries} retry` : undefined,
			on,
			toggle: () => setFilter(on ? null : o.text),
			title: `${on ? 'Show every job in the tree' : (JOB_TITLES[o.text] ?? `Show only the ${o.text} jobs in the tree`)}${o.text === 'running' && workers !== null ? `\nWorkers in use now: ${workers}` : ''}`
		};
	});
}

/**
 * The counts a line shows. A single job's run (`quiet` false) shows every count that has something; a group shows only
 * the `loud` ones, and names its `done` outcome when none of those has anything. While the run goes, failed, running
 * and waiting keep their place at zero.
 */
export function pick(figs: Fig[], loud: string[], done: string | string[], quiet: boolean, live: boolean): Fig[] {
	// A pressed figure always stays, even at 0, so the filter it set can be taken off again.
	if (!quiet) return figs.filter((f) => f.n > 0 || f.on || (live && (f.key === 'failed' || f.key === 'running' || f.key === 'waiting')));
	const shown = figs.filter((f) => f.on || (loud.includes(f.key) && (f.n > 0 || (live && (f.key === 'failed' || f.key === 'running')))));
	const doneKeys = typeof done === 'string' ? [done] : done;
	return shown.some((f) => f.n > 0 || f.on) || live ? shown : figs.filter((f) => doneKeys.includes(f.key) && f.n > 0);
}

/** The bar's parts: every figure that fills it, in the figures' order, as shares of the total. */
export const segments = (figs: Fig[], total: number) => (total ? figs.filter((f) => f.n && f.colour !== 'transparent').map((f) => ({ key: f.key, share: f.n / total, colour: f.colour })) : []);
/** The bar's title: every state with a count. */
export const barTitle = (figs: Fig[], total: number, unit: string) => `${plural(total, unit)}: ${figs.filter((f) => f.n).map((f) => `${groupedCount(f.n)} ${f.word}`).join(' · ')}`;
