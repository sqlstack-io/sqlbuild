// Preview rows: the first rows a model's query returns, run against the build's own target, with
// upstreams it doesn't build read from another one. The rows here are made up from the model's
// name and columns until the server can run a preview.

import type { ApiClient, Scope } from '$lib/api';

export type PreviewColumn = { name: string; type: string };

export type PreviewRows = {
	model: string;
	columns: PreviewColumn[];
	rows: (string | number | null)[][];
	/** The LIMIT the query ran with. */
	limit: number;
	/** Upstream models read from `from` instead of this target, because this target hasn't built them. */
	readFrom: { from: string; models: string[] } | null;
	/** How long the query took, in seconds. */
	seconds: number;
};

/** The row limits a preview offers; the limit goes into the query, as `dbt show --limit` does. */
export const PREVIEW_LIMITS = [10, 100, 500, 1000] as const;
export type PreviewLimit = (typeof PREVIEW_LIMITS)[number];
/** Rows a preview reads unless another limit is picked. */
export const PREVIEW_LIMIT: PreviewLimit = 100;

const shortName = (model: string) => model.split('.').pop() ?? model;

/** Columns guessed from the model's name when the catalog doesn't list them. */
function guessColumns(model: string): PreviewColumn[] {
	const name = shortName(model);
	if (/customer/.test(name)) return [col('customer_id', 'BIGINT'), col('name', 'VARCHAR'), col('first_order_at', 'TIMESTAMP'), col('lifetime_orders', 'BIGINT'), col('lifetime_cents', 'BIGINT')];
	if (/payment/.test(name)) return [col('payment_id', 'BIGINT'), col('order_id', 'BIGINT'), col('method', 'VARCHAR'), col('status', 'VARCHAR'), col('amount_cents', 'BIGINT')];
	if (/revenue|daily/.test(name)) return [col('order_date', 'DATE'), col('orders', 'BIGINT'), col('revenue_cents', 'BIGINT'), col('refunded_cents', 'BIGINT')];
	if (/item|line/.test(name)) return [col('order_id', 'BIGINT'), col('line_no', 'INTEGER'), col('product_id', 'BIGINT'), col('quantity', 'INTEGER'), col('line_total_cents', 'BIGINT')];
	if (/order/.test(name)) return [col('order_id', 'BIGINT'), col('customer_id', 'BIGINT'), col('ordered_at', 'TIMESTAMP'), col('status', 'VARCHAR'), col('total_cents', 'BIGINT')];
	if (/product/.test(name)) return [col('product_id', 'BIGINT'), col('name', 'VARCHAR'), col('category', 'VARCHAR'), col('price_cents', 'BIGINT')];
	return [col('id', 'BIGINT'), col('name', 'VARCHAR'), col('updated_at', 'TIMESTAMP')];
}
const col = (name: string, type: string): PreviewColumn => ({ name, type });

/** A small generator seeded by the model's name, so a model previews the same rows each time. */
function seeded(text: string) {
	let s = 2166136261;
	for (const ch of text) s = Math.imul(s ^ ch.charCodeAt(0), 16777619) >>> 0;
	return () => {
		s = (Math.imul(s, 1664525) + 1013904223) >>> 0;
		return s / 2 ** 32;
	};
}

/** A value too long for its column, to show truncation and the full value on click. */
const LONG = 'Customer asked for the delivery to be left with the neighbour at number 14 if nobody answers, and for a paper receipt in the box';

const NAMES = ['Ada Byrne', 'Kofi Mensah', 'Lena Vogel', 'Ravi Iyer', 'Maya Okafor', 'Tom Hale', 'Ines Duarte', 'Sam Wu', 'Noor Haddad', 'Ewan Price'];
const WORDS: Record<string, string[]> = {
	status: ['completed', 'completed', 'completed', 'shipped', 'returned'],
	method: ['card', 'card', 'bank_transfer', 'gift_card'],
	category: ['kitchen', 'garden', 'stationery', 'outdoor']
};

/** Amounts in minor units: pence or cents. */
const MONEY = /_(cents|minor)$/;

/** Makes a row's amounts agree: what's paid is at most the total, and what's outstanding is the rest. */
function settle(columns: PreviewColumn[], row: (string | number | null)[], next: () => number) {
	const at = (prefix: string) => columns.findIndex((c) => MONEY.test(c.name) && c.name.startsWith(prefix));
	const total = [at('amount'), at('total')].find((i) => i >= 0) ?? -1;
	if (total < 0 || typeof row[total] !== 'number') return row;
	const paid = at('paid');
	if (paid >= 0) row[paid] = next() < 0.7 ? row[total] : Math.round((row[total] as number) * next());
	const owed = at('outstanding');
	if (owed >= 0) row[owed] = (row[total] as number) - (paid >= 0 ? (row[paid] as number) : 0);
	return row;
}

function cell(c: PreviewColumn, i: number, next: () => number): string | number | null {
	const t = c.type.toUpperCase();
	if (c.name.endsWith('_id')) return c.name === 'order_id' || c.name === 'payment_id' ? 1000 + i * 7 + Math.floor(next() * 5) : 1 + Math.floor(next() * 400);
	if (WORDS[c.name]) return WORDS[c.name][Math.floor(next() * WORDS[c.name].length)];
	if (c.name === 'name') return NAMES[i % NAMES.length];
	if (c.name === 'email') return i % 17 === 5 ? '' : i % 23 === 11 ? null : `${NAMES[i % NAMES.length].toLowerCase().replace(' ', '.')}${i >= NAMES.length ? i : ''}@example.com`;
	if (c.name === 'note' || c.name === 'notes' || c.name === 'description') return i % 4 === 1 ? LONG : i % 6 === 3 ? '' : null;
	if (t === 'DATE') return `2026-12-${String(16 - i).padStart(2, '0')}`;
	if (t.startsWith('TIMESTAMP')) return `2026-12-${String(16 - (i >> 1)).padStart(2, '0')} ${String(8 + Math.floor(next() * 12)).padStart(2, '0')}:${String(Math.floor(next() * 60)).padStart(2, '0')}:00`;
	if (MONEY.test(c.name)) return c.name.startsWith('refunded') && next() < 0.6 ? 0 : Math.round(500 + next() * 24000);
	if (/INT|NUMBER|DECIMAL|DOUBLE|FLOAT/.test(t)) return 1 + Math.floor(next() * (c.name === 'line_no' || c.name === 'quantity' ? 4 : 40));
	if (/BOOL/.test(t)) return next() < 0.5 ? 'true' : 'false';
	const roll = next();
	return roll < 0.08 ? null : roll < 0.12 ? '' : roll > 0.95 ? `${c.name}_${i + 1} ${LONG}` : `${c.name}_${i + 1}`;
}

/**
 * The rows a model previews: its `columns` when the catalog lists them, else columns guessed from its
 * name; `readFrom` names the upstreams read from another target.
 */
export function previewRows(model: string, columns: PreviewColumn[] = [], readFrom: PreviewRows['readFrom'] = null, limit: number = PREVIEW_LIMIT): PreviewRows {
	const cols = columns.length ? columns : guessColumns(model);
	const next = seeded(model);
	const rows = Array.from({ length: limit }, (_, i) => settle(cols, cols.map((c) => cell(c, i, next)), next));
	return { model, columns: cols, rows, limit, readFrom, seconds: Math.round((0.2 + next() * 0.9 + limit / 2000) * 10) / 10 };
}

/** What a preview dialog steps through: a model and the code beside its rows. */
export type PreviewItem = {
	name: string;
	/** "Code change" on the Plan page, "SQL" on a model's page. */
	codeLabel: string;
	detail?: string;
	lines: { text: string; cls?: string }[] | null;
	/** Said in place of the code when there are no lines, such as while a diff is read. */
	noCode: string;
};

/** Where the prototype keeps the project's Preview setting, which a page's `preview_defer` parameter sets. */
const DEFER_KEY = 'sb-proto-preview-defer';
// Read as the module loads, before a page such as Plan rewrites its address: `?preview_defer=prod` turns it on, `=off` off.
if (typeof location !== 'undefined') {
	const asked = new URL(location.href).searchParams.get('preview_defer');
	if (asked !== null) localStorage.setItem(DEFER_KEY, asked);
}

/** The target the project has Preview read upstreams from when its own target hasn't built them, or null when Preview reads only from its own. */
export function previewDeferTarget(): string | null {
	const saved = typeof localStorage === 'undefined' ? null : localStorage.getItem(DEFER_KEY);
	return saved && saved !== 'off' ? saved : null;
}

/**
 * A model's preview inputs: the columns its current query returns, and the upstream models this target hasn't built,
 * which the preview reads from the target the project defers it to. The prototype takes each to exist there.
 */
export async function previewInputs(client: ApiClient, scope: Scope, model: string): Promise<{ columns: PreviewColumn[]; readFrom: PreviewRows['readFrom'] }> {
	const [node, { states }] = await Promise.all([client.getCatalogNode(scope, `model:${model}`), client.listNodeStates(scope)]);
	// An upstream model this target has no build of; a source is read where it is.
	const unbuilt = (node?.upstream ?? []).filter((key) => key.startsWith('model:') && !states[key]?.lastBuild);
	const from = previewDeferTarget();
	return {
		columns: (node?.queryColumns ?? []).filter((c) => c.type),
		readFrom: from && unbuilt.length ? { from, models: unbuilt.map((key) => key.slice('model:'.length)) } : null
	};
}

/** Where a preview's narrow table ends, from a page's `table_edge` parameter: `fill` stretches its last column to the frame, `end` stops the table at its last column. */
const EDGE_KEY = 'sb-proto-table-edge';
if (typeof location !== 'undefined') {
	const asked = new URL(location.href).searchParams.get('table_edge');
	if (asked !== null) localStorage.setItem(EDGE_KEY, asked);
}
export function previewTableEdge(): 'fill' | 'end' {
	return typeof localStorage !== 'undefined' && localStorage.getItem(EDGE_KEY) === 'end' ? 'end' : 'fill';
}

/** Extra milliseconds each preview takes, from a page's `preview_delay` parameter, to show a slow query. */
const DELAY_KEY = 'sb-proto-preview-delay';
if (typeof location !== 'undefined') {
	const asked = new URL(location.href).searchParams.get('preview_delay');
	if (asked !== null) localStorage.setItem(DELAY_KEY, asked);
}
const extraDelay = () => (typeof localStorage === 'undefined' ? 0 : Number(localStorage.getItem(DELAY_KEY)) || 0);
/** The most rows a model's table holds, from a page's `preview_rows` parameter, to show a short result; 0 for no cap. */
const ROWS_KEY = 'sb-proto-preview-rows';
if (typeof location !== 'undefined') {
	const asked = new URL(location.href).searchParams.get('preview_rows');
	if (asked !== null) localStorage.setItem(ROWS_KEY, asked);
}
const tableRows = () => (typeof localStorage === 'undefined' ? 0 : Number(localStorage.getItem(ROWS_KEY)) || 0);

/** Reads a preview after a short pause, as a warehouse query would take; `columns` may still be being read. */
export async function runPreview(model: string, columns: PreviewColumn[] | Promise<PreviewColumn[]> = [], readFrom: PreviewRows['readFrom'] = null, limit: number = PREVIEW_LIMIT): Promise<PreviewRows> {
	const result = previewRows(model, await Promise.resolve(columns).catch(() => []), readFrom, tableRows() ? Math.min(limit, tableRows()) : limit);
	result.limit = limit;
	return new Promise((resolve) => setTimeout(() => resolve(result), 250 + result.seconds * 300 + extraDelay()));
}

