// A project shaped like a large real one whose folders read each other, for Lineage's loop folders:
// 13 top-level folders, 3,405 nodes, dense forward lineage, and overlapping loops of folders (python ⇄
// sources ⇄ b, a ⇄ c, and functions, far left, read by a, far right, and reading it back). Every node
// reads only nodes made before it; the loops come from a few nodes of a folder that read a folder
// drawn after it. `?mock&loops` draws it; `?mock&loops=worst` adds one more such read, python reading
// i, so a single loop takes in most folders. Deterministic. Pure apart from wrapping the client it is given.

import type { ApiClient } from '../client';
import type { CatalogNode } from '../types';

/** Each folder, left to right, with how many nodes it holds and the folders it reads forward. */
const FOLDERS: [string, number, string[]][] = [
	['seeds', 101, []],
	['functions', 50, ['seeds']],
	['python', 542, ['seeds']],
	['sources', 348, ['seeds', 'python']],
	['b', 322, ['sources', 'python']],
	['d', 64, ['b', 'python', 'seeds']],
	['e', 51, ['d', 'sources']],
	['f', 17, ['e', 'b']],
	['g', 3, ['f', 'd']],
	['h', 288, ['g', 'e', 'b']],
	['i', 88, ['h', 'f', 'sources']],
	['c', 194, ['i', 'g', 'h']],
	['a', 1337, ['c', 'functions', 'h', 'i']]
];

/** The reads that close loops: the last nodes of the first folder read the second, drawn after it. */
const BACK: [string, string][] = [
	['python', 'sources'],
	['sources', 'b'],
	['c', 'a'],
	['functions', 'a']
];
/** The one more read of the worst case: python reads i, so python to i is one loop. */
const WORST: [string, string] = ['python', 'i'];

const NOUNS = ['events', 'daily_totals', 'snapshot', 'latest', 'history', 'summary', 'mapped', 'enriched', 'curated', 'keys', 'lookup', 'changes', 'facts', 'rollup', 'audit_trail'];
/** Nodes in a subfolder, so opening a large folder draws its parts rather than more cards than fit. */
const PER_PART = 120;

/** A small seeded generator, so the project is the same on every load. */
function random(seed: number) {
	return () => {
		seed = (seed + 0x6d2b79f5) | 0;
		let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
		t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
	};
}

/** The project's nodes, copies of `template`. */
export function loopsProjectNodes(template: CatalogNode, { worst = false }: { worst?: boolean } = {}): CatalogNode[] {
	const rand = random(7);
	const pick = <T>(xs: readonly T[]) => xs[Math.floor(rand() * xs.length)];
	const back = worst ? [...BACK, WORST] : BACK;
	/** Each folder's keys, and the reads that close a loop, two per folder read back. */
	const plan = FOLDERS.map(([folder, count, reads]) => {
		const keys = Array.from({ length: count }, (_, i) => `${folder}__${NOUNS[i % NOUNS.length]}_${String(Math.floor(i / NOUNS.length)).padStart(2, '0')}`);
		const closing = back.filter(([f]) => f === folder).flatMap(([, t]) => [t, t]);
		return { folder, count, reads, keys, closing };
	});
	// What others may read of each folder: all but its last nodes, which close loops and which nothing reads.
	const readable = new Map(plan.map((p) => [p.folder, p.keys.slice(0, p.count - p.closing.length)]));
	const nodes: CatalogNode[] = [];
	for (const { folder, count, reads, keys, closing } of plan) {
		const parts = Math.ceil(count / PER_PART);
		keys.forEach((key, i) => {
			const closes = i >= count - closing.length ? closing[i - (count - closing.length)] : null;
			const upstream: string[] = [];
			if (i > 0) upstream.push(keys[Math.max(0, i - 1 - Math.floor(rand() * 20))]);
			if (closes) upstream.push(pick(readable.get(closes)!));
			else if (reads.length && (i === 0 || rand() < 0.45)) {
				upstream.push(pick(readable.get(pick(reads))!));
				if (rand() < 0.2) upstream.push(pick(readable.get(pick(reads))!));
			}
			const part = parts > 1 ? `/part_${String(Math.floor(i / PER_PART) + 1).padStart(2, '0')}` : '';
			const ext = folder === 'python' ? 'py' : 'sql';
			nodes.push({ ...template, key, group: `${folder}${part}`, path: `sql/models/${folder}${part}/${key}.${ext}`, upstream: [...new Set(upstream)], description: `${folder} model`, status: 'current', stale: [] });
		});
	}
	return nodes;
}

/** The client with its catalog replaced by the loops project. */
export function loopsProject(client: ApiClient, options: { worst?: boolean } = {}): ApiClient {
	return new Proxy(client, {
		get(target, prop, receiver) {
			const value = Reflect.get(target, prop, receiver);
			if (prop !== 'listCatalogNodes') return typeof value === 'function' ? value.bind(target) : value;
			return async (...args: Parameters<ApiClient['listCatalogNodes']>) => {
				const real = await target.listCatalogNodes(...args);
				const template = real.find((n) => n.kind === 'table') ?? real[0];
				return template ? loopsProjectNodes(template, options) : real;
			};
		}
	});
}
