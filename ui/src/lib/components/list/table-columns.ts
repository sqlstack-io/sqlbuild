// Column definitions for the shared list table, and the sizing rules every list follows. Pure; no side effects.

import { groupedCount } from '$lib/format/plural';

/** One column of a list table. */
export type TableColumn = {
	id: string;
	/** Header text; may be empty for a narrow column such as a checkbox. */
	label: string;
	/** A fixed width such as `140px`, or a share such as `30%`; columns without one share what is left. */
	width?: string;
	/** The least a column without a fixed width may shrink to, in pixels, before the table scrolls sideways. */
	minWidth?: number;
	align?: 'left' | 'right';
	/** Keep the cell on one line, cut with an ellipsis and the full text on hover. On by default. */
	truncate?: boolean;
	/** Header tooltip. */
	title?: string;
	/** A class for the column's header and body cells, for a page's own styling. */
	class?: string;
	/** A column the reader can widen or narrow by its header's edge; see ColumnResize. */
	resize?: ColumnResize;
};

/**
 * A resizable column. It opens as wide as the longest of `fit` needs, up to `cap`; a width the reader drags
 * to is remembered in this browser under `key` and wins from then on, until a double-click on the edge fits
 * the column again. Widths stay between `min` and `max`.
 */
export type ColumnResize = {
	key: string;
	/** The texts the column shows, to fit it to the longest. */
	fit: readonly string[];
	min: number;
	cap: number;
	max: number;
};

/** A column's width while it is resized: the remembered width, else the fitted one, held to its limits. */
export function resizedWidth(resize: ColumnResize, saved: number | null, fitted: number | null): number {
	if (saved !== null) return Math.round(Math.min(resize.max, Math.max(resize.min, saved)));
	return Math.round(Math.min(resize.cap, Math.max(resize.min, fitted ?? resize.min)));
}

/** Below this width every list scrolls sideways rather than squeezing its columns; defined once for every list. */
export const TABLE_MIN_WIDTH = 880;

/** Above this many rows a list draws only the rows in view. */
export const WINDOW_ABOVE = 200;

/** A column without a fixed width or a minimum keeps at least this much room. */
const FLEX_MIN = 120;

/**
 * The table's minimum width: the shared minimum, or what its columns need when that is more. A share such
 * as `30%` takes that share of the whole table, so the other columns' widths and minimums need the rest.
 */
export function tableMinWidth(columns: readonly TableColumn[], base = TABLE_MIN_WIDTH): number {
	let rest = 0;
	let shares = 0;
	for (const c of columns) {
		if (c.width?.endsWith('%')) shares += Number.parseFloat(c.width) / 100;
		else rest += c.width?.endsWith('px') ? Number.parseFloat(c.width) : (c.minWidth ?? FLEX_MIN);
	}
	return Math.max(base, Math.ceil(rest / Math.max(1 - shares, 0.05)));
}

/** Whether a list of this many rows is windowed. */
export const windowed = (count: number) => count > WINDOW_ABOVE;

/** The classes a body cell takes from its column. */
export function cellClasses(column: TableColumn | undefined): string[] {
	if (!column) return [];
	return [column.truncate === false ? 'wrap' : 'trunc', ...(column.align === 'right' ? ['num'] : []), ...(column.class ? column.class.split(/\s+/) : [])];
}

/** "12 of 40" for a list's toolbar, or just "40" when nothing is filtered out. */
export const ofTotal = (shown: number, total: number) => (shown === total ? groupedCount(total) : `${groupedCount(shown)} of ${groupedCount(total)}`);
