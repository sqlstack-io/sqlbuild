// How a failed node's error reads: a check that stopped it, or a Python exception's traceback. Pure.

import type { RunNode, RunNodeError } from '$lib/api';

/** The error code sqb gives a node that failed on an error-severity check. */
export const CHECK_FAILED_CODE = 'R006';

const TRACEBACK = 'Traceback (most recent call last):';

/** The Python traceback in an error's text, from its first line, or null when it holds none. */
export function tracebackOf(text: string | null | undefined): string | null {
	const at = text?.indexOf(TRACEBACK) ?? -1;
	return text && at >= 0 ? text.slice(at) : null;
}

/** A failed node's error text: what the node carries, or what was read for it on request. */
export function errorTextOf(n: RunNode, loaded: RunNodeError | null): string | null {
	return n.errorDetail ?? loaded?.message ?? n.errorMessage ?? null;
}

/**
 * A Python error's line and the place it names at its end, `(File "…", line N, in f)`, apart: the line
 * says what went wrong, and the place goes where locations go. Null when the line names no place.
 */
export function pythonPlace(line: string): { message: string; file: string; line: number } | null {
	const m = /^(.*\S)\s*\(File "([^"]+)", line (\d+)(?:, in [^)]*)?\)\s*$/.exec(line);
	return m ? { message: m[1], file: m[2], line: Number(m[3]) } : null;
}

/** An error's one line: a traceback's exception, such as `KeyError: 'segment'`, else its first line. */
export function errorHeadline(text: string | null | undefined): string | null {
	if (!text) return null;
	const lines = text.split('\n').filter((l) => l.trim());
	if (!tracebackOf(text)) return lines[0] ?? null;
	return [...lines].reverse().find((l) => /^[A-Za-z_][\w.]*(Error|Exception|Warning|Interrupt|Exit)\b/.test(l)) ?? lines.at(-1) ?? null;
}
