// The run log's one filter: the text in its box. Every quick filter on the run page only adds its own words to
// that text or takes them out, so typing the same words by hand does exactly the same. What is shown, what is
// pressed and the "Showing …" line are all read back from the text. The app says what its words mean. Pure.

import type { LogLine } from './log';

/** Whether a row counts as an error: a failed line of a node, or the run losing its worker; not the run's own summary line. */
export function isError(e: Pick<LogLine, 'level' | 'category' | 'loss'>): boolean {
	return e.level === 'error' && (e.category !== 'run' || !!e.loss);
}

const words = (text: string) => text.trim().split(/\s+/).filter(Boolean);
const keyOf = (word: string) => (word.includes(':') ? word.slice(0, word.indexOf(':')).toLowerCase() : null);

/** Whether the box's text holds every word of `text`. */
export function holdsText(query: string, text: string): boolean {
	const have = new Set(words(query).map((w) => w.toLowerCase()));
	return words(text).every((w) => have.has(w.toLowerCase()));
}

/**
 * A quick filter's click: when the text holds its words, they come out and everything else stays;
 * otherwise they go in, in place of any word with the same `key:` (one level, one outcome at a time).
 * The result ends in a space when it holds anything, as after picking a suggestion.
 */
export function toggleText(query: string, text: string): string {
	const mine = words(text);
	const lower = new Set(mine.map((w) => w.toLowerCase()));
	const kept = holdsText(query, text)
		? words(query).filter((w) => !lower.has(w.toLowerCase()))
		: [...words(query).filter((w) => { const k = keyOf(w); return !(k && mine.some((m) => keyOf(m) === k)); }), ...mine];
	return kept.length ? `${kept.join(' ')} ` : '';
}

/** A quick filter's words and what the "Showing …" line calls them. */
export type QuickFilter = { text: string; label: string };

/** What the "Showing …" line says for the text: a quick filter's name when the text is exactly its words, else the text itself. */
export function describeQuery(query: string, quick: readonly QuickFilter[]): { label: string; typed: boolean } | null {
	const own = words(query);
	if (!own.length) return null;
	const same = (a: string[], b: string[]) => a.length === b.length && a.every((w) => b.some((x) => x.toLowerCase() === w.toLowerCase()));
	const named = quick.find((q) => same(words(q.text), own));
	return named ? { label: named.label, typed: false } : { label: own.join(' '), typed: true };
}

/** The level filters every log has, by what they show. */
export const LEVEL_FILTERS = {
	errors: { text: 'level:error', label: 'errors' },
	warnings: { text: 'level:warn', label: 'warnings' },
	info: { text: 'level:info', label: 'info' },
	debug: { text: 'level:debug', label: 'debug' }
} satisfies Record<string, QuickFilter>;
