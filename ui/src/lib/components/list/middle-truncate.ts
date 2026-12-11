// Where a long name is cut: between a start that may be cut short and an end that always shows. Names of
// nodes and jobs often share a long start and differ only at the end (`…_to_compressed`, `…_to_s3`), so
// the end is what must stay in view. Pure; no side effects.

/** The end kept whole: at least this many characters, ending on a separator where one falls in range. */
const TAIL_MIN = 10;
const TAIL_MAX = 24;

/**
 * The name as a start and an end: the end runs from a separator (`_`, `.`, `/`, `-`) chosen so it holds
 * at least TAIL_MIN characters and at most TAIL_MAX, or is the last TAIL_MIN characters when no separator
 * falls in that range. A name too short to need it is all start.
 */
export function splitTail(name: string): { head: string; tail: string } {
	if (name.length <= TAIL_MAX + 4) return { head: name, tail: '' };
	const from = name.length - TAIL_MAX - 1;
	const to = name.length - TAIL_MIN - 1;
	for (let i = from; i <= to; i++) {
		if ('_./-'.includes(name[i]) && !'_./-'.includes(name[i + 1] ?? '')) return { head: name.slice(0, i + 1), tail: name.slice(i + 1) };
	}
	return { head: name.slice(0, -TAIL_MIN), tail: name.slice(-TAIL_MIN) };
}

/** `prev` when `next` holds the same names in the same order, so what depends on the list sees no change. */
export function sameList(prev: string[], next: string[]): string[] {
	return prev.length === next.length && prev.every((t, i) => t === next[i]) ? prev : next;
}
