import { describe, expect, it } from 'vitest';
import { formatDuration } from './time';

describe('a duration', () => {
	it('is no time yet for a run that started after the clock last ticked, never negative', () => {
		expect(formatDuration('2026-12-02T10:00:00.400Z', null, Date.parse('2026-12-02T10:00:00Z'))).toBe('0.0s');
	});

	it('counts from the start to the end once the run has ended', () => {
		expect(formatDuration('2026-12-02T10:00:00Z', '2026-12-02T10:01:05Z', 0)).toBe('1m 5s');
	});
});
