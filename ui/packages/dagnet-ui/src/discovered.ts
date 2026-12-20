import type { RunRef } from './run-status';

/** One discovered set of the current snapshot, as `readDiscovered` reads it back, with the nodes its items became. */
export type DiscoveredSet = {
	name: string;
	status: 'ok' | 'failed' | 'never';
	items: number;
	fetchedAt: string | null;
	lastGoodAt: string | null;
	digest: string | null;
	/** Why the newest fetch failed, secrets masked. */
	error: string | null;
	checkEverySeconds: number | null;
	/** The tags of the result the set serves, such as `release` and `plan_digest`. */
	tags: Record<string, string>;
	/** The `for_each` assets reading the set. */
	assets: string[];
	/** Each item's node, with the item's arguments. */
	nodes: { key: string; asset: string; step: string; args: Record<string, string> }[];
};

/** A box framing a discovered set's steps, under their asset's name. */
export type DiscoveredBox = { set: string; status: DiscoveredSet['status']; release: string | null; releaseFull: string | null; error: string | null };
export type JobBox = { jobKey: string; nodes: string[]; lastRun?: RunRef | null; discovered?: DiscoveredBox };

/** How a discovered set's newest fetch went (`DiscoveredSetStatus`). */
export const discoveredStatusLabel: Record<DiscoveredSet['status'], string> = {
	ok: 'Fetched',
	failed: 'Fetch failed',
	never: 'Never fetched'
};
export const discoveredStatusTone: Record<DiscoveredSet['status'], string> = {
	ok: 'var(--sb-success)',
	failed: 'var(--sb-warning)',
	never: 'var(--sb-text-faint)'
};

/** The sets with at least one node in the job. */
export function setsInJob(sets: DiscoveredSet[], keys: string[]): DiscoveredSet[] {
	const inJob = new Set(keys);
	return sets.filter((s) => s.nodes.some((n) => inJob.has(n.key)));
}

/** A hash as people quote it: its first 7 characters, without an algorithm prefix. */
export function shortHash(hash: string | null | undefined): string | null {
	return hash ? hash.replace(/^[a-z0-9]+:/, '').slice(0, 7) : null;
}

/** One box per asset of each set, around the asset's steps in the job. */
export function discoveredBoxes(sets: DiscoveredSet[], keys: string[]): JobBox[] {
	const inJob = new Set(keys);
	return sets.flatMap((s) =>
		s.assets.map((asset) => ({
			jobKey: asset,
			nodes: s.nodes.filter((n) => n.asset === asset && inJob.has(n.key)).map((n) => n.key),
			discovered: { set: s.name, status: s.status, release: shortHash(s.tags.release), releaseFull: s.tags.release ?? null, error: s.error }
		}))
	);
}

/** The set and item behind a node, or null for a node no set made. */
export function itemOf(sets: DiscoveredSet[], key: string): { set: DiscoveredSet; item: DiscoveredSet['nodes'][number] } | null {
	for (const set of sets) {
		const item = set.nodes.find((n) => n.key === key);
		if (item) return { set, item };
	}
	return null;
}
