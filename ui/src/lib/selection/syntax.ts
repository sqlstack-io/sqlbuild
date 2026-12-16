// SQLBuild's selection syntax, read by sqb's own parser (`selector-syntax.ts`): whitespace-separated tokens are
// unioned; a token's comma parts are intersected; each part may carry `+` before (upstream) and after (downstream),
// which expands that part alone before the intersection; `a~b` is the nodes on the paths from `a` to `b`. Pure: it
// reads text and never decides what exists.

import { readSelection, SELECTOR_KINDS, type ParsedPart } from './selector-syntax';

/** One comma part of a token, such as `+tag:finance`. */
export type Part = {
	raw: string;
	/** `+` before: everything upstream too. */
	up: boolean;
	/** `+` after: everything downstream too. */
	down: boolean;
	/** The kind written before the colon; `null` for a bare name or folder. */
	type: string | null;
	/** The kind sqb reads it as: `name` for a bare name, `path` for a bare folder; `null` when it refuses the part. */
	kind: string | null;
	value: string;
	/** `a~b`: the two ends of a path. */
	between: [string, string] | null;
	/** Why sqb refuses the part, such as S002 for a `+` inside a name. */
	error: { code: string; message: string } | null;
};

/** A whitespace-separated token: its comma parts and where it sits in the text. */
export type Token = { raw: string; start: number; end: number; parts: Part[] };

/**
 * A part as written, so editing it keeps what the person typed, such as `staging/` or a half-typed `tag:`; sqb's
 * parser decides only whether it is valid, its kind and its path's ends.
 */
function part(raw: string, parsed: ParsedPart | undefined): Part {
	const up = raw.startsWith('+');
	const down = raw.length > 1 && raw.endsWith('+');
	const core = raw.replace(/^\++/, '').replace(/\++$/, '');
	const colon = core.indexOf(':');
	const type = colon > 0 && !core.includes('~') ? core.slice(0, colon) : null;
	const written = { raw, up, down, type, value: type ? core.slice(colon + 1) : core };
	const tilde = core.indexOf('~');
	const between: [string, string] | null = tilde >= 0 ? [core.slice(0, tilde), core.slice(tilde + 1)] : null;
	if (!parsed || 'error' in parsed) return { ...written, kind: null, between, error: parsed && 'error' in parsed ? parsed.error : null };
	if ('path' in parsed) return { ...written, type: null, value: core, kind: null, between: parsed.path, error: null };
	return { ...written, kind: parsed.kind, between: null, error: null };
}

function token(text: string, t: { start: number; end: number; parts: ParsedPart[] }): Token {
	return { raw: text.slice(t.start, t.end), start: t.start, end: t.end, parts: t.parts.map((p) => part(text.slice(p.start, p.end), p)) };
}

export function parsePart(raw: string): Part {
	return part(raw, readSelection(raw)[0]?.parts[0]);
}

/** A part's text, as `sqb` takes it. */
export function partText(p: Pick<Part, 'up' | 'down' | 'type' | 'value'>): string {
	return `${p.up ? '+' : ''}${p.type ? `${p.type}:` : ''}${p.value}${p.down ? '+' : ''}`;
}

export function parseToken(raw: string, start = 0): Token {
	const [read] = readSelection(raw);
	if (!read) return { raw, start, end: start + raw.length, parts: [part(raw, undefined)] };
	const t = token(raw, read);
	return { ...t, start, end: start + raw.length };
}

/** The tokens of a selection text, with their positions in it. */
export function parseSelection(text: string): Token[] {
	return readSelection(text).map((t) => token(text, t));
}

/** The token list as one selection text, single-spaced. */
export const joinTokens = (tokens: readonly string[]) => tokens.filter(Boolean).join(' ');

/** A bare name sqb reads as a folder, as it reads `models/staging`. */
export const isFolder = (p: Part) => p.kind === 'path' && p.type === null;

/** Whether sqb accepts `type` before a colon. */
export const isKnownType = (type: string) => SELECTOR_KINDS.includes(type);
