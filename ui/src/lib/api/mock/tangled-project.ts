// A project whose folders all wait on each other, for the work budget of Lineage's Expand all: six top-level
// folders, each with four subfolders of four folders of 36 models, 3,456 in all. One chain visits every leaf
// folder in turn at each step, so every folder waits on every other at every depth, both ways, and its
// layout takes the compound path. The same shape as the real-server stress project. Turned on with
// `?mock&tangled`. Pure apart from wrapping the client it is given.

import type { ApiClient } from '../client';
import type { CatalogNode } from '../types';

const TOPS = ['north', 'south', 'east', 'west', 'central', 'coastal'];
const SUBS = ['a', 'b', 'c', 'd'];
const LEAVES = ['p', 'q', 'r', 's'];
const PER_LEAF = 36;

/** The tangled project's nodes, copies of `template`; deterministic. */
export function tangledProjectNodes(template: CatalogNode): CatalogNode[] {
	const leaves = SUBS.flatMap((s) => LEAVES.flatMap((l) => TOPS.map((t) => [t, s, l] as const)));
	const nodes: CatalogNode[] = [];
	let previous: string | null = null;
	for (let i = 0; i < PER_LEAF; i++)
		for (const [t, s, l] of leaves) {
			const key = `${t}_${s}${l}_${String(i).padStart(2, '0')}`;
			nodes.push({ ...template, key, group: `${t}/${s}/${l}`, path: `sql/models/${t}/${s}/${l}/${key}.sql`, upstream: previous ? [previous] : [], description: 'Orders by region' });
			previous = key;
		}
	return nodes;
}

/** The client with its catalog replaced by the tangled project. */
export function tangledProject(client: ApiClient): ApiClient {
	return new Proxy(client, {
		get(target, prop, receiver) {
			const value = Reflect.get(target, prop, receiver);
			if (prop !== 'listCatalogNodes') return typeof value === 'function' ? value.bind(target) : value;
			return async (...args: Parameters<ApiClient['listCatalogNodes']>) => {
				const real = await target.listCatalogNodes(...args);
				const template = real.find((n) => n.kind === 'table') ?? real[0];
				return template ? tangledProjectNodes(template) : real;
			};
		}
	});
}
