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

function part(raw: string, parsed: ParsedPart | undefined): Part {
	if (!parsed || 'error' in parsed) return { raw, up: false, down: false, type: null, kind: null, value: raw, between: null, error: parsed && 'error' in parsed ? parsed.error : null };
	const { upstream: up, downstream: down } = parsed;
	if ('path' in parsed) return { raw, up, down, type: null, kind: null, value: parsed.path.join('~'), between: parsed.path, error: null };
	const type = raw.includes(`${parsed.kind}:`) ? parsed.kind : null;
	return { raw, up, down, type, kind: parsed.kind, value: parsed.value, between: null, error: null };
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
