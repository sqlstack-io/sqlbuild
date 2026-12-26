import { describe, expect, it } from 'vitest';
import type { GroupStatus } from '$lib/api';
import { sortFolders, cappedFolders } from './overview-panels';

const folder = (group: string, total: number, failed = 0, changed = 0, behind = 0): GroupStatus => ({ group, total, current: total - failed - changed, changed, behind, failed });

describe('build status by folder', () => {
	it('sorts by failed, then changed, then behind, then size, then name', () => {
		const sorted = sortFolders([folder('orders', 5), folder('customers', 9), folder('inventory', 3, 0, 0, 2), folder('billing', 4, 0, 1), folder('returns', 2, 1), folder('alpha', 9)]);
		expect(sorted.map((g) => g.group)).toEqual(['returns', 'billing', 'inventory', 'alpha', 'customers', 'orders']);
	});

	it('shows at most eight folders, most urgent first, however many need attention', () => {
		const calm = Array.from({ length: 12 }, (_, i) => folder(`calm_${String(i).padStart(2, '0')}`, 20 - i));
		const attention = Array.from({ length: 10 }, (_, i) => folder(`busy_${i}`, 1, 0, 0, 1));
		expect(cappedFolders(calm).rows.map((g) => g.group)).toEqual(calm.slice(0, 8).map((g) => g.group));
		const mixed = cappedFolders([...calm, ...attention]);
		expect(mixed.rows).toHaveLength(8);
		expect(mixed.rows.every((g) => g.behind)).toBe(true);
		expect([mixed.total, mixed.attention]).toEqual([22, 10]);
		expect(cappedFolders(calm.slice(0, 3))).toMatchObject({ total: 3, attention: 0 });
	});
});
