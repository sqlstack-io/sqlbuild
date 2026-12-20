// Counts in words, with the right singular or plural. Pure; no side effects.

/**
 * One formatter for every count: `toLocaleString` with a locale builds a new formatter on each call, which on
 * a page drawing thousands of nodes was most of the time spent reading its data.
 */
const GROUPED = new Intl.NumberFormat('en');

/** A count with its thousands grouped: `1,204`. */
export const groupedCount = (n: number) => GROUPED.format(n);

/** `n` and its noun, singular for exactly one: `1 run`, `3 runs`, `1,204 nodes`; irregular plurals pass `many`. */
export function plural(n: number, one: string, many = `${one}s`): string {
	return `${groupedCount(n)} ${n === 1 ? one : many}`;
}

/** Just the noun, for a count drawn apart from it, e.g. a bold number: `node` or `nodes`. */
export const noun = (n: number, one: string, many = `${one}s`) => (n === 1 ? one : many);

export function formatBytes(bytes: number | null | undefined): string {
	if (bytes == null) return '—';
	const units = ['B', 'KB', 'MB', 'GB', 'TB'];
	let v = bytes;
	let i = 0;
	while (v >= 1024 && i < units.length - 1) {
		v /= 1024;
		i += 1;
	}
	return `${v < 10 && i ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
}
