import { describe, expect, it } from 'vitest';
import type { SettingSource } from '$lib/api/types/operate';
import { settingSourceRows } from './setting-sources';

const row = (setting: string, value: unknown, runValue: unknown, v: string | null = null): SettingSource => ({ setting, var: v, value, run: 'r1', runValue });

describe('settingSourceRows', () => {
	it('names the run for its own values and the value a typed flag replaced', () => {
		expect(
			settingSourceRows('build', [
				row('full_refresh', true, true),
				row('vars', 30, 7, 'day'),
				row('vars', 'late run', 'late run', 'note'),
				row('warehouse', 'WH_L', 'WH_S')
			])
		).toEqual([
			{ flag: '--full-refresh', origin: 'from run r1', fromRun: true },
			{ flag: '--vars day=30', origin: 'from command line (run r1 had 7)', fromRun: false },
			{ flag: '       note=late run', origin: 'from run r1', fromRun: true },
			{ flag: '--warehouse=WH_L', origin: 'from command line (run r1 had WH_S)', fromRun: false }
		]);
	});

	it('writes an attached flag as the CLI reads it: alone when on, and a list joined by commas', () => {
		expect(settingSourceRows('build', [row('changed', true, true)]).map((r) => r.flag)).toEqual(['--changed']);
		expect(settingSourceRows('build', [row('changed', ['definition', 'source_data'], null)]).map((r) => r.flag)).toEqual(['--changed=definition,source_data']);
	});

	it("shows a run's setting a typed flag replaced with the run's value, and a typed one the run never had", () => {
		expect(settingSourceRows('build', [row('start_cursor_int', 5, null), row('start_cursor_ts', null, '2026-12-01T00:00:00+00:00')])).toEqual([
			{ flag: '--start-cursor-int=5', origin: 'from command line', fromRun: false },
			{ flag: '--start-cursor-ts=2026-12-01T00:00:00+00:00', origin: 'from run r1, replaced by the command line', fromRun: false }
		]);
	});
});
