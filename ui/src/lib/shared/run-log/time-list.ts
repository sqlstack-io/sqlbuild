// A list kept in time order as items join and leave it, for lists a live run grows a few items at a time. Pure.

/** Where an item sits: by time, then by its source (a ranked kind or run), then by its place in that source. */
export type Place = { at: string; source: number; index: number };

const before = (a: Place, b: Place): boolean => {
	const c = a.at.localeCompare(b.at);
	return c !== 0 ? c < 0 : a.source !== b.source ? a.source < b.source : a.index < b.index;
};

/** Changes this many items or more and the list is sorted again whole, rather than each placed in turn. */
const RESORT_AT = 256;

/**
 * Items in time order, ties in their sources' order, as a stable sort of the sources one after another gives.
 * `items` is handed out as it stands: a change makes a new array, so a list handed out before stays as it was.
 */
export class TimeList<T> {
	items: T[] = [];
	#places: Place[] = [];
	/** Whether this round's changes already work on a copy of what was handed out. */
	#copied = false;

	/** Starts a round of changes; `items` stays the same array until one of them changes it. */
	begin(): void {
		this.#copied = false;
	}

	/** Replaces the list with `pairs`, sorted once. */
	reset(pairs: [Place, T][]): void {
		pairs.sort((a, b) => (before(a[0], b[0]) ? -1 : before(b[0], a[0]) ? 1 : 0));
		this.#places = pairs.map((p) => p[0]);
		this.items = pairs.map((p) => p[1]);
		this.#copied = true;
	}

	/** Applies `out` (places to take out) and `in` (items to put in), each place used once. */
	change(out: readonly Place[], add: readonly [Place, T][]): void {
		if (!out.length && !add.length) return;
		if (out.length + add.length >= RESORT_AT) {
			const gone = new Set(out.map((p) => this.#index(p)));
			const kept: [Place, T][] = [];
			for (let i = 0; i < this.items.length; i++) if (!gone.has(i)) kept.push([this.#places[i], this.items[i]]);
			this.reset([...kept, ...add]);
			return;
		}
		if (!this.#copied) {
			this.#places = this.#places.slice();
			this.items = this.items.slice();
			this.#copied = true;
		}
		for (const p of out) {
			const i = this.#index(p);
			this.#places.splice(i, 1);
			this.items.splice(i, 1);
		}
		for (const [p, item] of add) {
			const i = this.#slot(p);
			this.#places.splice(i, 0, p);
			this.items.splice(i, 0, item);
		}
	}

	/** The first index whose place is not before `p`. */
	#slot(p: Place): number {
		let lo = 0;
		let hi = this.#places.length;
		while (lo < hi) {
			const mid = (lo + hi) >> 1;
			if (before(this.#places[mid], p)) lo = mid + 1;
			else hi = mid;
		}
		return lo;
	}

	/** The index of the item at `p`, which must be in the list. */
	#index(p: Place): number {
		const i = this.#slot(p);
		const at = this.#places[i];
		if (!at || at.at !== p.at || at.source !== p.source || at.index !== p.index) throw new Error(`No item at ${p.at} (${p.source}/${p.index}) in the list`);
		return i;
	}
}

/** How far a list that only grows has been read: the count read and the last item, which a list read on from still holds there. */
export type Cursor<T> = { read: number; last: T | undefined };

export const cursor = <T>(): Cursor<T> => ({ read: 0, last: undefined });

const NONE: readonly never[] = [];

/** What `list` added since `c` last read it, moving `c` on; null when `list` is not the list `c` read, such as a replaced one. */
export function readOn<T>(c: Cursor<T>, list: readonly T[]): readonly T[] | null {
	if (list.length < c.read || (c.read > 0 && list[c.read - 1] !== c.last)) return null;
	if (list.length === c.read) return NONE;
	const added = list.slice(c.read);
	c.read = list.length;
	c.last = list[list.length - 1];
	return added;
}

/**
 * Lists that only grow, merged into one in time order, with ties in the lists' order: what a stable sort of them,
 * one after another, gives. A merge again takes in only what each list added; a list replaced rather than grown, or
 * lists given in another order, merge afresh.
 */
export class TimeMerge<T> {
	#list = new TimeList<T>();
	#read = new Map<string, Cursor<T>>();
	#order: string[] = [];

	constructor(private readonly at: (item: T) => string) {}

	merge(lists: readonly (readonly [key: string, items: readonly T[]])[]): T[] {
		const same = lists.length === this.#order.length && lists.every(([key], i) => this.#order[i] === key);
		const add: [Place, T][] = [];
		if (same) {
			for (let source = 0; source < lists.length; source++) {
				const [key, items] = lists[source];
				const c = this.#read.get(key)!;
				const from = c.read;
				const added = readOn(c, items);
				if (!added) return this.#afresh(lists);
				for (let i = 0; i < added.length; i++) add.push([{ at: this.at(added[i]), source, index: from + i }, added[i]]);
			}
			this.#list.begin();
			this.#list.change([], add);
			return this.#list.items;
		}
		return this.#afresh(lists);
	}

	#afresh(lists: readonly (readonly [key: string, items: readonly T[]])[]): T[] {
		this.#order = lists.map(([key]) => key);
		this.#read = new Map();
		const all: [Place, T][] = [];
		lists.forEach(([key, items], source) => {
			const c = cursor<T>();
			readOn(c, items);
			this.#read.set(key, c);
			items.forEach((item, index) => all.push([{ at: this.at(item), source, index }, item]));
		});
		this.#list.reset(all);
		return this.#list.items;
	}
}
