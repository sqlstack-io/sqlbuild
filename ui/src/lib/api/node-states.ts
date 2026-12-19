// Node build state apart from the node listing: the listing is read once per snapshot, and the
// states that change as runs finish are applied to it. Pure; no side effects.

import { shortName } from '$lib/build-area/labels';
import type { CatalogNode, NodeState, NodeStatusDelta, StaleReason } from './types/build';

/** The state part of a listed node. */
export function stateOf(node: CatalogNode): NodeState {
	return {
		lastBuild: node.lastBuild,
		lastOutcome: node.lastOutcome,
		definitionChanged: !!node.stale?.some((r) => r.reason === 'changed'),
		checks: node.checks,
		status: node.status,
		statusAt: node.statusAt,
		sourceFreshness: node.sourceFreshness
	};
}

/** The reason a node whose definition changed since its last build is stale, keeping a fuller one already held. */
function changedReason(node: CatalogNode, state: NodeState): StaleReason[] {
	if (!state.definitionChanged || !state.lastBuild) return [];
	const held = node.stale?.find((r) => r.reason === 'changed');
	return [held ?? { reason: 'changed', change: 'definition', detail: 'The definition changed since it was last built here.', since: state.lastBuild.builtAt }];
}

/** A node with `state` in place of its own; behind is left to `withBehind`, which needs every node. */
function withState(node: CatalogNode, state: NodeState): CatalogNode {
	const kept = (node.stale ?? []).filter((r) => r.reason !== 'changed');
	return { ...node, lastBuild: state.lastBuild, lastOutcome: state.lastOutcome, checks: state.checks, status: state.status, statusAt: state.statusAt, sourceFreshness: state.sourceFreshness, stale: [...changedReason(node, state), ...kept] };
}

/**
 * When the data a node reads last changed: its own last build, or for a view, which reads its
 * upstream when queried, the newest data behind it. Null when nothing behind it is built.
 */
function dataTimes(listed: (key: string) => CatalogNode | undefined): (key: string) => number | null {
	const memo = new Map<string, number | null>();
	const at = (key: string): number | null => {
		if (memo.has(key)) return memo.get(key) ?? null;
		memo.set(key, null);
		const node = listed(key);
		let time = node?.lastBuild ? Date.parse(node.lastBuild.builtAt) : null;
		if (node?.kind === 'view') {
			const upstream = node.upstream.flatMap((k) => at(k) ?? []);
			time = upstream.length ? Math.max(...upstream) : null;
		}
		memo.set(key, time);
		return time;
	};
	return at;
}

/**
 * Upstream nodes with newer data than this node's own last build. Views read their upstream when
 * queried, so they are never behind, and an unbuilt node is not built yet rather than behind.
 */
function behindOf(node: CatalogNode, dataAt: (key: string) => number | null): StaleReason[] {
	const builtAt = node.lastBuild?.builtAt;
	if (!builtAt || node.kind === 'view') return [];
	const newer = node.upstream.flatMap((key) => {
		const at = dataAt(key);
		return at !== null && at > Date.parse(builtAt) ? [{ key, at }] : [];
	});
	if (!newer.length) return [];
	const since = new Date(Math.min(...newer.map((n) => n.at))).toISOString();
	const names = newer.map((n) => shortName(n.key));
	const detail = `${names.length === 1 ? names[0] : `${names.length} upstream nodes`} ${names.length === 1 ? 'has' : 'have'} newer data than this build.`;
	return [{ reason: 'behind', upstream: newer.map((n) => n.key), detail, since }];
}

const behindKey = (reasons: StaleReason[]) => JSON.stringify(reasons.filter((r) => r.reason === 'behind'));

/**
 * Nodes with the "behind" reason worked out again from upstream build times, for its explanation
 * (which upstream, since when); whether a node is behind is the server's `status`. A node whose behind reasons
 * did not change is returned as it was, so views keyed on it do not redraw.
 */
export function withBehind(nodes: CatalogNode[]): CatalogNode[] {
	const byKey = new Map(nodes.map((node) => [node.key, node]));
	const dataAt = dataTimes((key) => byKey.get(key));
	return nodes.map((node) => withBehindOf(node, dataAt));
}

function withBehindOf(node: CatalogNode, dataAt: (key: string) => number | null): CatalogNode {
	const behind = behindOf(node, dataAt);
	const own = node.stale ?? [];
	if (behindKey(own) === JSON.stringify(behind)) return node;
	return { ...node, stale: [...own.filter((r) => r.reason !== 'behind'), ...behind] };
}

/** A listing's nodes by key and position, and the nodes reading each: what a listing says, which states never change. */
type ListingIndex = { at: Map<string, number>; readers: Map<string, string[]> };
/** Each listing's index, carried to the listing a states change makes from it, so it is built once per listing read. */
const indexes = new WeakMap<readonly CatalogNode[], ListingIndex>();
function listingIndex(nodes: readonly CatalogNode[]): ListingIndex {
	let index = indexes.get(nodes);
	if (index) return index;
	const at = new Map(nodes.map((node, i) => [node.key, i]));
	const readers = new Map<string, string[]>();
	for (const node of nodes) for (const up of node.upstream) (readers.get(up) ?? readers.set(up, []).get(up)!).push(node.key);
	indexes.set(nodes, (index = { at, readers }));
	return index;
}

/**
 * The listing with `states` applied; nodes without a state keep theirs, and states of unlisted nodes are ignored.
 * Work follows the change: the nodes given a state, and whether a node is behind is worked out again only for them
 * and the nodes reading them, through views, which read their upstream when queried.
 */
export function applyNodeStates(nodes: CatalogNode[], states: Record<string, NodeState>): CatalogNode[] {
	const index = listingIndex(nodes);
	const changed = Object.keys(states).filter((key) => index.at.has(key));
	if (!changed.length) return nodes;
	const applied = nodes.slice();
	for (const key of changed) {
		const i = index.at.get(key)!;
		applied[i] = withState(applied[i], states[key]);
	}
	const affected = new Set(changed);
	const through = [...changed];
	for (let key = through.pop(); key !== undefined; key = through.pop()) {
		for (const reader of index.readers.get(key) ?? []) {
			if (affected.has(reader)) continue;
			affected.add(reader);
			if (applied[index.at.get(reader)!].kind === 'view') through.push(reader);
		}
	}
	const dataAt = dataTimes((key) => {
		const i = index.at.get(key);
		return i === undefined ? undefined : applied[i];
	});
	for (const key of affected) {
		const i = index.at.get(key)!;
		applied[i] = withBehindOf(applied[i], dataAt);
	}
	indexes.set(applied, index);
	return applied;
}

/**
 * What to do with a `node_status` change given the version held: apply it, ignore one already
 * covered, or read every state again after a gap, a `full` change or before any version is held.
 */
export function deltaAction(held: number | null, delta: NodeStatusDelta): 'apply' | 'ignore' | 'refetch' {
	if (held !== null && delta.version <= held) return 'ignore';
	if (held === null || delta.full || delta.previousVersion !== held) return 'refetch';
	return 'apply';
}
