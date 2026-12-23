// Keeps `:has()` from restyling whole pages. A `:has()` with nothing in front of it, as in
// `.svelte-flow__node > :has(> .cface)`, may match any element, so Chrome restyles the whole document
// on every DOM change while its stylesheet is loaded: on a live run's page, every scroll step of the
// run tree restyled all of the page. Anchor it to a class or element (`.card:has(…)`), or select the
// element another way.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { describe, expect, it } from 'vitest';

const SRC = new URL('../', import.meta.url).pathname;

/** Line numbers of `:has(` with no compound in front of it: at the start, or after a space, combinator, `(` or `,`. */
export function bareHas(source: string): number[] {
	const lineOf = (index: number) => source.slice(0, index).split('\n').length;
	return [...source.matchAll(/(^|[\s>+~(,]):has\(/g)].map((m) => lineOf(m.index + m[1].length));
}

function styleFiles(dir: string): string[] {
	return readdirSync(dir).flatMap((name) => {
		const path = join(dir, name);
		return statSync(path).isDirectory() ? styleFiles(path) : /\.(svelte|css)$/.test(path) ? [path] : [];
	});
}

describe('bare :has() selectors', () => {
	it('flags a :has() with nothing in front of it', () => {
		expect(bareHas(':global(.graph .node > :has(> .face)) { color: red }')).toEqual([1]);
		expect(bareHas('a,\n:has(.x) {}')).toEqual([2]);
		expect(bareHas(':global(:has(.x)) {}')).toEqual([1]);
		expect(bareHas('.kv:has(.type) > div {}')).toEqual([]);
		expect(bareHas('<td class="[&:has([role=checkbox])]:pr-0">')).toEqual([]);
		expect(bareHas(':is(.a, .b):has(.c) {}')).toEqual([]);
	});

	it('finds none in the UI', () => {
		const found = [...styleFiles(SRC), ...styleFiles(join(SRC, '../node_modules/@sqlstack/dagnet-ui/src'))].flatMap((path) => bareHas(readFileSync(path, 'utf8')).map((line) => `${relative(SRC, path)}:${line}`));
		expect(found, 'Anchor :has() to a class or element, or select the element another way').toEqual([]);
	});
});
