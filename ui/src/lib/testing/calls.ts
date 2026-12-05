// For tests: how much work a piece of code does, counted rather than timed. Node only.

import { Session } from 'node:inspector/promises';

/**
 * The calls `work` makes to functions defined in the modules whose path ends with one of `files`, counted by V8's
 * precise coverage: a count of work, the same on a busy machine as on an idle one. A loop's iterations are not
 * calls; a callback handed to `map` or `sort` is called once per item.
 */
export async function callsIn(files: readonly string[], work: () => unknown): Promise<number> {
	const session = new Session();
	session.connect();
	try {
		await session.post('Profiler.enable');
		await session.post('Profiler.startPreciseCoverage', { callCount: true, detailed: false });
		// Taking the coverage resets its counts, so the next take holds only what `work` called.
		await session.post('Profiler.takePreciseCoverage');
		work();
		const { result } = await session.post('Profiler.takePreciseCoverage');
		const scripts = result.filter((script) => files.some((file) => script.url.split('?')[0].endsWith(file)));
		if (scripts.length !== files.length) throw new Error(`Coverage found ${scripts.map((s) => s.url).join(', ') || 'none'} for ${files.join(', ')}`);
		// A function's first range is the whole function: its count is how often it was called. The module's own
		// top-level range runs once, on import.
		return scripts.reduce((sum, script) => sum + script.functions.filter((f) => f.functionName || f.ranges[0].startOffset > 0).reduce((n, f) => n + f.ranges[0].count, 0), 0);
	} finally {
		await session.post('Profiler.stopPreciseCoverage').catch(() => {});
		session.disconnect();
	}
}
