import { describe, expect, it } from 'vitest';
import type { RunNode } from '$lib/api';
import { errorHeadline, errorTextOf, pythonPlace, tracebackOf } from './failures';

describe('a failed node’s error', () => {
	it('finds a Python traceback in its text, from its first line, and none in a warehouse error', () => {
		const printed = 'scoring batch 3\nTraceback (most recent call last):\n  File "models/ml/score.py", line 9, in score\nKeyError: \'segment\'';
		expect([tracebackOf(printed), tracebackOf('Division by zero'), tracebackOf(null)]).toEqual([
			'Traceback (most recent call last):\n  File "models/ml/score.py", line 9, in score\nKeyError: \'segment\'',
			null,
			null
		]);
	});

	it('reads its text from the node, else from the error read for it', () => {
		const node = (extra: Partial<RunNode>) => ({ errorDetail: null, errorMessage: null, ...extra }) as RunNode;
		const loaded = { nodeKey: 'model:orders', errorCode: null, message: 'Division by zero', file: null, warnings: [] };
		expect([errorTextOf(node({ errorDetail: 'full text' }), loaded), errorTextOf(node({}), loaded), errorTextOf(node({ errorMessage: 'first line' }), null), errorTextOf(node({}), null)]).toEqual([
			'full text',
			'Division by zero',
			'first line',
			null
		]);
	});

	it('reads a traceback by its exception and any other error by its first line', () => {
		const traceback = 'Traceback (most recent call last):\n  ... 12 earlier lines\n  File "models/ml/score.py", line 9, in score\n    row["segment"]\nKeyError: \'segment\'\n';
		expect([errorHeadline(traceback), errorHeadline('Division by zero\nin margin_pct'), errorHeadline(null)]).toEqual(["KeyError: 'segment'", 'Division by zero', null]);
	});

	it("takes the place a Python error names at its end apart from what went wrong, and leaves any other line whole", () => {
		expect(pythonPlace('ConnectionError: feed answered 503 (page 14) (File "loaders/feeds.py", line 210, in load)')).toEqual({ message: 'ConnectionError: feed answered 503 (page 14)', file: 'loaders/feeds.py', line: 210 });
		expect([pythonPlace('KeyError: \'segment\''), pythonPlace('Conversion Error: date field value out of range (2026-02-30)')]).toEqual([null, null]);
	});
});
