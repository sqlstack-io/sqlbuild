import { describe, expect, it } from 'vitest';
import type { CostPrice } from '$lib/api';
import { change, shareOf } from './format';

// $3 a credit, so 1 credit is $3.00.
const price: CostPrice = { usdPerCredit: 3, source: 'config' };

describe('change against the period before', () => {
	it('gives the dollars and what it was, not a percentage, when the period before was tiny', () => {
		// $0.12 → $68.19: a percentage (+56,725%) says nothing.
		expect(change(22.73, 0.04, price)).toEqual({ delta: '+$68.07', note: 'was $0.12', tone: 'up' });
	});

	it('says new when nothing was spent before', () => {
		expect(change(5, 0, price)).toEqual({ delta: '+$15.00', note: 'new', tone: 'up' });
	});

	it('gives a drop in dollars and percent, gone entirely as −100%', () => {
		expect(change(30, 40, price)).toEqual({ delta: '−$30.00', note: '−25%', tone: 'down' });
		expect(change(0, 40, price)).toEqual({ delta: '−$120', note: '−100%', tone: 'down' });
	});

	it('calls a change of under 3% flat, and no cost in either period nothing', () => {
		expect(change(101, 100, price)).toEqual({ delta: '+$3.00', note: '+1%', tone: 'flat' });
		expect(change(100, 100, price)).toEqual({ delta: '±$0.00', note: '±0%', tone: 'flat' });
		expect(change(0, 0, price)).toBeNull();
		// Under a cent either way reads as flat, whatever the percentage.
		expect(change(0.002, 0.001, price)?.tone).toBe('flat');
		expect(change(0.001, 0, price)?.tone).toBe('flat');
	});

	it('shows a percentage once the period before cost at least a tenth of this one', () => {
		// 10 → 100 is +900%; just below a tenth it reads as what it was.
		expect(change(100, 10, price)?.note).toBe('+900%');
		expect(change(100, 9.99, price)?.note).toBe('was $29.97');
	});

	it('works in credits without a price', () => {
		expect(change(12, 0.5, null)).toEqual({ delta: '+11.5 credits', note: 'was 0.50 credits', tone: 'up' });
	});
});

describe('share of the total', () => {
	it('draws its bar at the fraction its number shows', () => {
		for (const [part, total] of [
			[43, 100],
			[64, 100],
			[1, 3],
			[2, 3]
		]) {
			const s = shareOf(part, total);
			expect(s.fraction).toBeCloseTo(part / total, 10);
			expect(s.text).toBe(`${Math.round(s.fraction * 100)}%`);
		}
	});

	it('marks a share below half a percent, and has none of nothing', () => {
		expect(shareOf(0.04, 100)).toEqual({ fraction: 0.0004, text: '<1%' });
		expect(shareOf(5, 0)).toEqual({ fraction: 0, text: '—' });
	});
});
