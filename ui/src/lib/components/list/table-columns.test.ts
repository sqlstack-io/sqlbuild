import { describe, expect, it } from 'vitest';
import { splitTail } from './middle-truncate';
import { TABLE_MIN_WIDTH, WINDOW_ABOVE, cellClasses, ofTotal, resizedWidth, tableMinWidth, windowed } from '@sqlstack/ui-kit/list/table-columns';

describe('list table columns', () => {
	it('keeps the shared minimum width unless the columns need more', () => {
		expect(tableMinWidth([{ id: 'name', label: 'Name' }, { id: 'kind', label: 'Kind', width: '140px' }])).toBe(TABLE_MIN_WIDTH);
		const wide = Array.from({ length: 6 }, (_, i) => ({ id: `c${i}`, label: '', width: '200px' }));
		expect(tableMinWidth(wide)).toBe(1200);
		// A 30% share leaves 70% for the 300 px the other column needs.
		expect(tableMinWidth([{ id: 'a', label: '', minWidth: 300 }, { id: 'b', label: '', width: '30%' }], 0)).toBe(429);
	});

	it('windows lists above the threshold only', () => {
		expect(windowed(WINDOW_ABOVE)).toBe(false);
		expect(windowed(WINDOW_ABOVE + 1)).toBe(true);
	});

	it('truncates cells by default, wraps on request, and right-aligns numbers', () => {
		expect(cellClasses({ id: 'n', label: '' })).toEqual(['trunc']);
		expect(cellClasses({ id: 'n', label: '', truncate: false, align: 'right' })).toEqual(['wrap', 'num']);
		expect(cellClasses(undefined)).toEqual([]);
	});

	it('sizes a resizable column to its names up to the cap, or to the width the reader dragged it to', () => {
		const r = { key: 'k', fit: [], min: 120, cap: 420, max: 900 };
		expect(resizedWidth(r, null, 260.4)).toBe(260);
		expect(resizedWidth(r, null, 700)).toBe(420);
		expect(resizedWidth(r, null, 40)).toBe(120);
		expect(resizedWidth(r, null, null)).toBe(120);
		// A dragged width may pass the cap, up to the most.
		expect(resizedWidth(r, 640, 260)).toBe(640);
		expect(resizedWidth(r, 2000, 260)).toBe(900);
	});

	it('cuts a long name before an end that starts after a separator, so names that differ at the end read apart', () => {
		expect(splitTail('stg_partner_orders_with_customer_daily_attributes_to_compressed')).toEqual({ head: 'stg_partner_orders_with_customer_daily_', tail: 'attributes_to_compressed' });
		// Not just after a doubled separator: the end starts at a word.
		expect(splitTail(`${'a'.repeat(20)}__partner_orders_feed`)).toEqual({ head: `${'a'.repeat(20)}__`, tail: 'partner_orders_feed' });
		expect(splitTail('a'.repeat(40))).toEqual({ head: 'a'.repeat(30), tail: 'a'.repeat(10) });
		expect(splitTail('stg_orders_with_customers_x')).toEqual({ head: 'stg_orders_with_customers_x', tail: '' });
	});

	it('counts what the toolbar shows', () => {
		expect(ofTotal(12, 40)).toBe('12 of 40');
		expect(ofTotal(5000, 5000)).toBe('5,000');
	});
});
