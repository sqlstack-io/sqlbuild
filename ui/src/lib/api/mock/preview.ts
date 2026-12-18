// The mock server's previews: rows made up from a model's declared columns, or from its name when it declares none,
// seeded by its name so a model previews the same rows each time.

import type { PreviewResult } from '../types';

type MockColumn = { name: string; type: string };

const shortName = (model: string) => model.split('.').pop() ?? model;

/** Columns guessed from the model's name when the catalog doesn't list them. */
function guessColumns(model: string): MockColumn[] {
	const name = shortName(model);
	if (/customer/.test(name)) return [col('customer_id', 'BIGINT'), col('name', 'VARCHAR'), col('first_order_at', 'TIMESTAMP'), col('lifetime_orders', 'BIGINT'), col('lifetime_cents', 'BIGINT')];
	if (/payment/.test(name)) return [col('payment_id', 'BIGINT'), col('order_id', 'BIGINT'), col('method', 'VARCHAR'), col('status', 'VARCHAR'), col('amount_cents', 'BIGINT')];
	if (/revenue|daily/.test(name)) return [col('order_date', 'DATE'), col('orders', 'BIGINT'), col('revenue_cents', 'BIGINT'), col('refunded_cents', 'BIGINT')];
	if (/item|line/.test(name)) return [col('order_id', 'BIGINT'), col('line_no', 'INTEGER'), col('product_id', 'BIGINT'), col('quantity', 'INTEGER'), col('line_total_cents', 'BIGINT')];
	if (/order/.test(name)) return [col('order_id', 'BIGINT'), col('customer_id', 'BIGINT'), col('ordered_at', 'TIMESTAMP'), col('status', 'VARCHAR'), col('total_cents', 'BIGINT')];
	if (/product/.test(name)) return [col('product_id', 'BIGINT'), col('name', 'VARCHAR'), col('category', 'VARCHAR'), col('price_cents', 'BIGINT')];
	return [col('id', 'BIGINT'), col('name', 'VARCHAR'), col('updated_at', 'TIMESTAMP')];
}
const col = (name: string, type: string): MockColumn => ({ name, type });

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
function settle(columns: MockColumn[], row: (string | number | null)[], next: () => number) {
	const at = (prefix: string) => columns.findIndex((c) => MONEY.test(c.name) && c.name.startsWith(prefix));
	const total = [at('amount'), at('total')].find((i) => i >= 0) ?? -1;
	if (total < 0 || typeof row[total] !== 'number') return row;
	const paid = at('paid');
	if (paid >= 0) row[paid] = next() < 0.7 ? row[total] : Math.round((row[total] as number) * next());
	const owed = at('outstanding');
	if (owed >= 0) row[owed] = (row[total] as number) - (paid >= 0 ? (row[paid] as number) : 0);
	return row;
}

function cell(c: MockColumn, i: number, next: () => number): string | number | null {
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

/** The model's first `limit` made-up rows, after a pause as a warehouse query would take. */
export async function mockPreview(model: string, declared: MockColumn[], limit: number): Promise<PreviewResult> {
	const columns = declared.length ? declared : guessColumns(model);
	const next = seeded(model);
	const rows = Array.from({ length: limit }, (_, i) => settle(columns, columns.map((c) => cell(c, i, next)), next));
	const seconds = Math.round((0.2 + next() * 0.9 + limit / 2000) * 10) / 10;
	await new Promise((resolve) => setTimeout(resolve, 250 + seconds * 300));
	return { kind: 'rows', model, columns, rows, limit, readFrom: null, seconds };
}
