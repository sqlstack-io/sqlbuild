// Whole UTC days for a command's date range: what `--start-cursor-ts` and `--end-cursor-ts` hold for a day, and
// the days a typed word or part of a date means. Pure.

import { plural } from '@sqlstack/ui-kit/counts';

const DAY = 86_400_000;
export const START_FLAG = '--start-cursor-ts';
export const END_FLAG = '--end-cursor-ts';
/** The pair `sqb` types from the cursors of what is selected: timestamps for timestamp cursors, whole numbers for integer ones. */
export const PLAIN_FLAGS = ['--start-cursor', '--end-cursor'] as const;
/** The cursors of the incremental models and loaders a command selects; null when none has one, or the selection isn't known yet. */
export type CursorKind = 'timestamp' | 'integer' | 'mixed' | null;
export type Side = 'start' | 'end';

const ms = (day: string) => Date.parse(`${day}T00:00:00Z`);
/** The UTC day `at` falls in, as `YYYY-MM-DD`. */
export const dayOf = (at: number) => new Date(Math.floor(at / DAY) * DAY).toISOString().slice(0, 10);
export const isDay = (text: string) => /^\d{4}-\d{2}-\d{2}$/.test(text) && !Number.isNaN(ms(text)) && dayOf(ms(text)) === text;
export const addDays = (day: string, n: number) => dayOf(ms(day) + n * DAY);
/** Days from `a` to `b`, both counted: a day to itself is 1. */
export const daysIn = (a: string, b: string) => Math.round((ms(b) - ms(a)) / DAY) + 1;
export const monthStart = (day: string) => `${day.slice(0, 8)}01`;
export function addMonths(day: string, n: number): string {
	const d = new Date(ms(monthStart(day)));
	d.setUTCMonth(d.getUTCMonth() + n);
	return dayOf(d.getTime());
}
export const monthEnd = (day: string) => addDays(addMonths(day, 1), -1);
/** Whole months from `a`'s month to `b`'s. */
export const monthsBetween = (a: string, b: string) => (Number(b.slice(0, 4)) - Number(a.slice(0, 4))) * 12 + Number(b.slice(5, 7)) - Number(a.slice(5, 7));

/**
 * What a flag holds for a day. The start is the day's midnight. The end is the midnight after the last day, as the
 * page writes it today: the day shown is included, the timestamp is where the range stops.
 */
export const stampOf = (side: Side, day: string) => `${side === 'end' ? addDays(day, 1) : day}T00:00:00Z`;

/** The day a flag's value means; null unless it is a whole UTC day. */
export function dayIn(side: Side, value: string | true | null | undefined): string | null {
	// RFC 3339 allows a lower-case `t` and `z`, and `sqb` takes them.
	const found = typeof value === 'string' ? /^(\d{4}-\d{2}-\d{2})T00:00(:00(\.0+)?)?(Z|\+00:00)$/i.exec(value)?.[1] : undefined;
	if (!found || !isDay(found)) return null;
	return side === 'end' ? addDays(found, -1) : found;
}

const fmt = (day: string, options: Intl.DateTimeFormatOptions) => new Date(ms(day)).toLocaleDateString('en-GB', { ...options, timeZone: 'UTC' });
/** `9 Dec`, with the year when it isn't `today`'s. */
export const shortDay = (day: string, today: string) => fmt(day, { day: 'numeric', month: 'short', ...(day.slice(0, 4) === today.slice(0, 4) ? {} : { year: 'numeric' }) });
/** `Wed 9 Dec`, with the year when it isn't `today`'s. */
export const longDay = (day: string, today: string) => fmt(day, { weekday: 'short', day: 'numeric', month: 'short', ...(day.slice(0, 4) === today.slice(0, 4) ? {} : { year: 'numeric' }) });
export const monthLabel = (day: string) => fmt(day, { month: 'long', year: 'numeric' });
/** `Nov`: the month of a day. */
export const monthShort = (day: string) => fmt(day, { month: 'short' });

/**
 * A range's two flag values in words: `9 Dec – 15 Dec · 7 days`, `from 9 Dec` or `up to 15 Dec`. Null unless each
 * value given is a whole UTC day, as a midnight or a date, and the end isn't before the start. A date end includes
 * its day; a midnight end is the cutoff, so it ends the day before.
 */
export function windowText(start: unknown, end: unknown, today: string): string | null {
	const day = (side: Side, value: unknown) => (typeof value !== 'string' ? null : (dayIn(side, value) ?? (isDay(value) ? value : null)));
	const [first, last] = [day('start', start), day('end', end)];
	if ((start != null && !first) || (end != null && !last) || (!first && !last)) return null;
	if (first && last) return last < first ? null : first === last ? `${longDay(first, today)} · 1 day` : `${shortDay(first, today)} – ${shortDay(last, today)} · ${plural(daysIn(first, last), 'day')}`;
	return first ? `from ${shortDay(first, today)}` : `up to ${shortDay(last!, today)}`;
}

/** A whole-number cursor range in words: `1200 – 1300`, `1200` alone for one value, `from 1200` or `up to 1300`. Null unless each value given is a whole number. */
export function numberText(start: unknown, end: unknown): string | null {
	const whole = (value: unknown) => (typeof value === 'number' && Number.isInteger(value)) || (typeof value === 'string' && /^-?\d+$/.test(value));
	if ((start != null && !whole(start)) || (end != null && !whole(end)) || (start == null && end == null)) return null;
	if (start != null && end != null) return BigInt(start as string) === BigInt(end as string) ? `${start}` : `${start} – ${end}`;
	return start != null ? `from ${start}` : `up to ${end}`;
}

/** One suggested day: the word that means it, and a few words about it. */
export type DateRow = { label: string; day: string; about?: string };

export type DateAsk = {
	side: Side;
	/** What was typed after the flag. */
	query: string;
	/** The other end of the range, when the command holds it. */
	other: string | null;
	today: string;
};

/** The words that mean a day, for the side being typed. */
function words({ side, other, today }: DateAsk): DateRow[] {
	const yesterday = addDays(today, -1);
	if (side === 'end') {
		return [
			{ label: 'yesterday', day: yesterday, about: 'Latest whole day' },
			...(other ? [{ label: '1d', day: other }, { label: '7d', day: addDays(other, 6) }, { label: 'month-end', day: monthEnd(other) }] : [])
		];
	}
	return [
		{ label: 'yesterday', day: yesterday },
		{ label: '-7d', day: addDays(today, -7) },
		{ label: '-30d', day: addDays(today, -30) },
		{ label: 'month', day: monthStart(today), about: 'This month' },
		{ label: 'last-month', day: addMonths(today, -1), about: 'From last month' }
	];
}

/** Days a partly typed date could become: the days of a month once the month is typed, the first of each month before that. */
function typedDays(query: string, today: string): DateRow[] {
	const yesterday = addDays(today, -1);
	if (/^\d{4}-\d{2}-\d{2}t/i.test(query)) return isDay(query.slice(0, 10)) ? [{ label: query.slice(0, 10), day: query.slice(0, 10) }] : [];
	if (!/^\d{1,4}(-(\d{1,2}(-\d{0,2})?)?)?$/.test(query)) return [];
	if (query.length === 10) return isDay(query) ? [{ label: query, day: query }] : [];
	if (query.length >= 7) {
		const first = `${query.slice(0, 7)}-01`;
		if (!isDay(first)) return [];
		return Array.from({ length: daysIn(first, monthEnd(first)) }, (_, i) => addDays(first, i))
			.filter((day) => day.startsWith(query))
			.map((day) => ({ label: day, day }));
	}
	// The latest months first, back two years; a year before that lists its own months.
	const recent = Array.from({ length: 24 }, (_, i) => addMonths(yesterday, -i)).filter((day) => day.startsWith(query));
	const months = recent.length || query.length < 4 ? recent : Array.from({ length: 12 }, (_, i) => addMonths(`${query.slice(0, 4)}-01-01`, i)).filter((day) => isDay(day) && day.startsWith(query));
	return months.map((day) => ({ label: day, day }));
}

/**
 * The days to offer for what was typed: the words, a count of days such as `-14d`, and whole days completed from
 * part of a date. Only days the range can take: none after yesterday, none on the wrong side of the other end.
 * `miss` says why the typed text gives none. `later`: the typed text names a day not over yet, which plans as `sqb`
 * plans it, so the usual days are listed with none suggested.
 */
export function dateRows(ask: DateAsk): { rows: DateRow[]; miss: string | null; later?: boolean } {
	const { side, other, today } = ask;
	const yesterday = addDays(today, -1);
	const q = ask.query.toLowerCase();
	const all = words(ask);
	const fits = (day: string) => day <= yesterday && (!other || (side === 'end' ? day >= other : day <= other));
	const unique = (rows: DateRow[]) => rows.filter((row, i) => rows.findIndex((r) => r.day === row.day) === i);
	// A whole day already there lists every word, to change it.
	if (!q || dayIn('start', ask.query)) return { rows: unique(all.filter((r) => fits(r.day))), miss: null };
	// Digits alone are a date being typed, such as a year. A count of days says so: `-14` back from today for the start, or `14d`.
	const counted = /^(-?)(\d{1,4})(d?)$/.exec(q);
	const n = counted && (counted[1] ? side === 'start' : !!counted[3]) ? Number(counted[2]) : 0;
	const digits = /^\d+$/.test(q);
	const count: DateRow[] = !n ? [] : side === 'start' ? [{ label: `-${n}d`, day: addDays(today, -n) }] : other ? [{ label: `${n}d`, day: addDays(other, n - 1) }] : [];
	const found = unique([...all.filter((r) => r.label.startsWith(q) || (!digits && r.label.replace(/^-/, '').startsWith(q))), ...count, ...typedDays(q, today)]);
	const rows = found.filter((r) => fits(r.day));
	if (rows.length) return { rows, miss: null };
	const day = found[0]?.day;
	const said = '`' + ask.query + '`';
	// A day not over yet is left as typed: it plans as `sqb` plans it.
	if (day && day > yesterday) return { rows: unique(all.filter((r) => fits(r.day))), miss: null, later: true };
	const miss = !day
		? `Not a date: ${said}. Try \`yesterday\`, \`-7d\` or \`${yesterday}\``
		: side === 'end'
				? `${said} is before the start, ${shortDay(other!, today)}`
				: `${said} is after the end, ${shortDay(other!, today)}`;
	return { rows: unique(all.filter((r) => fits(r.day))), miss };
}
