// Keeps SQLBuild and DagNet on one UI: a view dagnet-ui exports changes only in dagnet-ui. SQLBuild may bind a shared
// view under the same name, as a host that renders it, but may not keep its own copy, renamed or not.
import { createHash } from 'node:crypto';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { basename, join, relative } from 'node:path';
import { describe, expect, it } from 'vitest';

const UI = new URL('../../', import.meta.url).pathname;
const SHARED = join(UI, 'node_modules/@sqlstack/dagnet-ui/src');

/** SQLBuild components that share a dagnet-ui name without rendering it, and why they stay. */
const SQLBUILD_ONLY: Record<string, string> = {
	'src/routes/runs/[id]/check-list.svelte': "the run log's audit results; DagNet's checks are nodes in the run tree"
};

function modules(dir: string): string[] {
	return readdirSync(dir).flatMap((name) => {
		const path = join(dir, name);
		if (statSync(path).isDirectory()) return modules(path);
		return /\.(svelte|ts)$/.test(name) && !/\.(test|d)\.ts$/.test(name) ? [path] : [];
	});
}

/** Content with whitespace folded, so reindenting a copy doesn't hide it. */
function digest(path: string): string {
	return createHash('sha256').update(readFileSync(path, 'utf8').replace(/\s+/g, ' ').trim()).digest('hex');
}

/** SQLBuild modules that copy a dagnet-ui view, each with the shared module it copies. */
export function copies(ui: string, shared: string, allowed: Record<string, string>): string[] {
	const sharedModules = modules(shared);
	const byDigest = new Map(sharedModules.map((path) => [digest(path), relative(shared, path)]));
	const components = new Map(sharedModules.filter((path) => path.endsWith('.svelte')).map((path) => [basename(path), relative(shared, path)]));
	return modules(join(ui, 'src')).flatMap((path) => {
		const file = relative(ui, path);
		const same = byDigest.get(digest(path));
		if (same) return [`${file} is dagnet-ui's ${same}`];
		const name = basename(path);
		const view = components.get(name);
		if (!view || name.startsWith('+') || file in allowed) return [];
		const host = readFileSync(path, 'utf8').includes(`'@sqlstack/dagnet-ui/${view}'`);
		return host ? [] : [`${file} shares dagnet-ui's ${view} without rendering it`];
	});
}

describe('dagnet-ui views', () => {
	it('are not copied into SQLBuild', () => {
		expect(copies(UI, SHARED, SQLBUILD_ONLY), 'Change the view in dagnet-ui and render it here, or list a SQL-only component in SQLBUILD_ONLY').toEqual([]);
	});

	it('list only components that still share a name', () => {
		const names = new Set(modules(SHARED).map((path) => basename(path)));
		expect(Object.keys(SQLBUILD_ONLY).filter((file) => !names.has(basename(file)))).toEqual([]);
	});
});
