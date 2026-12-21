// Lineage cards from catalog nodes. Pure; no side effects.

import type { Edge, Node } from '@xyflow/svelte';
import { cardLabel } from '@sqlstack/dagnet-ui/discovered-labels';
import type { CatalogNode, StaleReason } from '$lib/api';
import { FUNCTION_KINDS, PYTHON_KINDS, kindLine, nodeIconKey } from '$lib/build-area/labels';
import { PYTHON_FOLDER, folderOfDir } from '$lib/project-layout';

export type CardStatus = 'ok' | 'fail' | 'warn' | 'src' | 'none';
export type CardStale = 'changed' | 'compiled' | 'upstream' | 'behind';

export function cardStatus(node: CatalogNode): CardStatus {
	if (node.kind === 'source') return 'src';
	// The server's status: changed and behind are built, and show as a stale badge.
	switch (node.status) {
		case 'failed':
			return 'fail';
		case 'current':
		case 'changed':
		case 'behind':
			return 'ok';
		default:
			return 'none';
	}
}

/** The stale reason to show on a card: own changes first, then upstream changes, then behind. */
export function cardStale(reasons: StaleReason[]): CardStale | undefined {
	const changed = reasons.find((r) => r.reason === 'changed');
	if (changed && changed.reason === 'changed') return changed.change === 'compiled' ? 'compiled' : 'changed';
	if (reasons.some((r) => r.reason === 'changed_upstream')) return 'upstream';
	if (reasons.some((r) => r.reason === 'behind')) return 'behind';
	return undefined;
}

/** A card's stale badge, which follows the server's status; the reasons only say which kind of change. */
function staleBadge(node: CatalogNode): CardStale | undefined {
	const reasons = node.stale ?? [];
	if (node.status === 'changed') {
		const shown = cardStale(reasons);
		return shown === 'compiled' ? 'compiled' : 'changed';
	}
	if (node.status === 'behind') return 'behind';
	// A current node can still have an upstream whose definition changed: shown, but not as its status.
	return node.status === 'current' && cardStale(reasons) === 'upstream' ? 'upstream' : undefined;
}

export function checksBadge(node: CatalogNode): { checks?: string; checksColor?: string } {
	const c = node.checks;
	if (!c?.total) return {};
	// Mixed toward the text colour, as other warning and error text is, so the small badge reads on a tinted row.
	if (c.failing) return { checks: `✕ ${c.failing}`, checksColor: 'color-mix(in srgb, var(--sb-error) 75%, var(--foreground))' };
	if (c.warning) return { checks: `! ${c.warning}`, checksColor: 'color-mix(in srgb, var(--sb-warning) 75%, var(--foreground))' };
	return c.passing === c.total ? { checks: `✓ ${c.passing}` } : { checks: `${c.passing}/${c.total}` };
}

export function cardData(node: CatalogNode): Record<string, unknown> {
	return {
		name: node.key,
		label: cardLabel(node.key),
		kind: kindLine(node),
		group: node.group,
		nodeKind: node.kind,
		status: node.liveStatus ?? cardStatus(node),
		// A node the active run is building, or has just built, shows that, not whether it was stale.
		stale: node.liveStatus ? undefined : staleBadge(node),
		live: !!node.liveStatus,
		icon: nodeIconKey(node),
		lastBuiltAt: node.kind === 'source' ? (node.sourceFreshness?.loadedAt ?? undefined) : (node.statusAt ?? undefined),
		description: node.description || undefined,
		tags: node.tags,
		columnCount: node.columnCount || undefined,
		...checksBadge(node)
	};
}

export function catalogGraph(nodes: CatalogNode[]): { nodes: Node[]; edges: Edge[] } {
	return {
		nodes: nodes.map((n) => ({ id: n.key, type: 'asset', position: { x: 0, y: 0 }, data: cardData(n) })),
		edges: nodes.flatMap((n) => n.upstream.map((up) => ({ id: `${up}-${n.key}`, source: up, target: n.key, type: 'bezier' })))
	};
}

/** Above this many nodes the lineage opens with each folder closed into one card. */
export const GROUPED_ABOVE = 150;

/**
 * The folder a node lives in, as the project layout groups it (`folderOfDir`): a model's folder
 * below `sql/models/`, such as `marts/core`, a source's file below `sql/`, such as `sources/orders`,
 * or `python/exports` for a Python node; a declared group wins.
 */
export function folderOf(node: CatalogNode): string {
	let folder = folders.get(node);
	if (folder === undefined) folders.set(node, (folder = placeOf(node)));
	return folder;
}

/**
 * Each listed node's folder, worked out once: the listing's nodes are replaced, never changed, and every
 * page passes over all of them again (the Overview's folder counts, the folder view, the lineage).
 */
const folders = new WeakMap<CatalogNode, string>();

function placeOf(node: CatalogNode): string {
	if (node.group) return node.group;
	if (node.kind === 'source') return folderOfDir(node.path.replace(/\.[^./]+$/, '')) || 'sources';
	const slash = node.path.lastIndexOf('/');
	const folder = slash > 0 ? folderOfDir(node.path.slice(0, slash)) : '';
	if (folder) return folder;
	return node.kind === 'seed' ? 'seeds' : PYTHON_KINDS.includes(node.kind) ? PYTHON_FOLDER : FUNCTION_KINDS.includes(node.kind) ? 'functions' : 'models';
}

/**
 * Each source's managed loaders: the `loader` nodes the catalog lists among its upstream. A selection holds a
 * managed loader through the source it fills, as `sqb build` selects it, never by its own key.
 */
export function managedLoaders(nodes: readonly CatalogNode[]): Map<string, string[]> {
	const loaders = new Set(nodes.filter((n) => n.kind === 'loader').map((n) => n.key));
	const out = new Map<string, string[]>();
	if (!loaders.size) return out;
	for (const n of nodes) {
		if (n.kind !== 'source') continue;
		const fills = n.upstream.filter((k) => loaders.has(k));
		if (fills.length) out.set(n.key, fills);
	}
	return out;
}

/** The outermost folder around a node, such as `marts`, which the catalog filters and Overview counts by. */
export const topFolder = (node: CatalogNode): string => folderOf(node).split('/')[0];

/** A closed folder's card; `label` is its path below the open folder around it, when there is one. */
/** `noun` names what the folder counts: nodes, or jobs on a group's graph. */
export type GroupCard = { group: string; label?: string; count: number; ok: number; stale: number; failed: number; running?: number; skipped?: number; waiting?: number; notRun?: number; dimmed?: boolean; noun?: string; empty?: string };

/**
 * A folder's card: how many nodes it holds, and how many last built fine, are stale or failed. A node
 * a run is following counts by its state in that run instead, sources too, since the run loads them,
 * so every node the run holds is counted, the ones it ended without running too.
 */
export function groupCard(group: string, members: CatalogNode[]): GroupCard {
	const live = members.filter((n) => n.liveStatus);
	const built = members.filter((n) => !n.liveStatus && n.kind !== 'source');
	const inRun = (...states: NonNullable<CatalogNode['liveStatus']>[]) => live.filter((n) => states.includes(n.liveStatus!)).length;
	return {
		group,
		count: members.length,
		ok: built.filter((n) => n.status === 'current').length + inRun('ok', 'warn'),
		stale: built.filter((n) => n.status === 'changed' || n.status === 'behind').length,
		failed: built.filter((n) => n.status === 'failed').length + inRun('fail'),
		running: inRun('run'),
		skipped: inRun('skip'),
		waiting: inRun('wait'),
		notRun: inRun('notrun')
	};
}
