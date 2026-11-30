import { originalPositionFor, TraceMap } from '@jridgewell/trace-mapping';
import type { CDPSession } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

// The UI's JavaScript calls in a step, from V8's precise coverage call counts, mapped to source with the
// build's source maps (`npm run build -- --sourcemap`). `BUDGET_TRACE=1` prints the functions that
// called most in each step, by source line, which is how a step's budget is traced back to its code.

export const TRACE = !!process.env.BUDGET_TRACE;

type Origin = { source: string; line: number; name: string };
const origins = new Map<string, (offset: number) => Origin>();

/** Where the function starting at `offset` of the built script at `pathname` comes from. */
function originAt(pathname: string): (offset: number) => Origin {
	const known = origins.get(pathname);
	if (known) return known;
	const file = fileURLToPath(new URL(`../../build${pathname}`, import.meta.url));
	let source: string;
	let map: TraceMap;
	try {
		source = readFileSync(file, 'utf8');
		map = new TraceMap(readFileSync(`${file}.map`, 'utf8'));
	} catch (error) {
		throw new Error(`Counting the UI's calls needs the build's source maps; build with \`npm run build -- --sourcemap\`. ${error}`);
	}
	const lineStarts = [0];
	for (let i = 0; i < source.length; i++) if (source.charCodeAt(i) === 10) lineStarts.push(i + 1);
	const at = (offset: number): Origin => {
		let line = 0;
		for (let step = 1 << 20; step > 0; step >>= 1) if (line + step < lineStarts.length && lineStarts[line + step] <= offset) line += step;
		const pos = originalPositionFor(map, { line: line + 1, column: offset - lineStarts[line] });
		return { source: pos.source ?? pathname, line: pos.line ?? 0, name: pos.name ?? '' };
	};
	origins.set(pathname, at);
	return at;
}

/** Starts counting calls; each `takeCalls` returns the counts since the last and resets them. */
export async function startCalls(cdp: CDPSession) {
	await cdp.send('Profiler.enable');
	await cdp.send('Profiler.startPreciseCoverage', { callCount: true, detailed: false });
}
export const takeCalls = async (cdp: CDPSession) => (await cdp.send('Profiler.takePreciseCoverage')).result;

/**
 * The calls in a take made by the app's scripts at `origin`, less those whose source `skip` names. Only the
 * app's scripts count: Playwright's injected scripts poll locators on a timer, so their calls depend on how
 * fast the machine runs. With `BUDGET_TRACE`, prints the functions that called most, and the app's own after them, under `label`
 * when given.
 */
export function appCalls(result: Awaited<ReturnType<typeof takeCalls>>, origin: string, skip: (source: string) => boolean, label = ''): number {
	let calls = 0;
	const byFunction = new Map<string, number>();
	for (const script of result) {
		if (!script.url.startsWith(origin)) continue;
		const { pathname } = new URL(script.url);
		const at = pathname.endsWith('.js') ? originAt(pathname) : null;
		for (const fn of script.functions) {
			const n = fn.ranges[0].count;
			if (n === 0) continue;
			const where = at?.(fn.ranges[0].startOffset);
			if (where && skip(where.source)) continue;
			calls += n;
			if (!TRACE) continue;
			const key = where ? `${where.source.replace(/^.*?\/(src|node_modules)\//, '$1/')}:${where.line} ${fn.functionName || where.name}` : `${pathname} ${fn.functionName}`;
			byFunction.set(key, (byFunction.get(key) ?? 0) + n);
		}
	}
	if (TRACE) {
		const sorted = [...byFunction].sort((a, b) => b[1] - a[1]);
		// The busiest functions, then the app's own beyond them, which Svelte's runtime would otherwise crowd out.
		const top = [...sorted.slice(0, 15), ...sorted.slice(15).filter(([k]) => k.startsWith('src/')).slice(0, 25)];
		console.info(`CALLS ${calls}${label ? ` ${label}` : ''}\n${top.map(([k, n]) => `  ${String(n).padStart(8)} ${k}`).join('\n')}`);
	}
	return calls;
}
