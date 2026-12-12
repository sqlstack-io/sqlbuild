// Where a node a run built went once it left the catalog, from the renames and moves the server recorded. Pure.

import type { MigrationEvent } from '$lib/api';
import { shortName } from '$lib/build-area/labels';

/**
 * The key of the catalog node that `key` became, following from its name each rename or move recorded after `since`
 * (when the run built it), the earliest first, until one is in `listed`; null when none leads to a listed node. A
 * name used again after a rename isn't confused with the node the run built.
 */
export function renamedTo(key: string, since: string, listed: { key: string }[], migrations: MigrationEvent[]): string | null {
	const kind = key.slice(0, key.indexOf(':') + 1);
	const keys = new Set(listed.map((n) => n.key));
	const seen = new Set<string>();
	let after = Number.isNaN(Date.parse(since)) ? -Infinity : Date.parse(since);
	for (let name = shortName(key); !seen.has(name); ) {
		seen.add(name);
		const next = migrations
			.filter((m) => m.originModel === name && m.destinationModel !== name && Date.parse(m.createdAt) >= after)
			.sort((a, b) => Date.parse(a.createdAt) - Date.parse(b.createdAt))[0];
		if (!next) return null;
		if (keys.has(kind + next.destinationModel)) return kind + next.destinationModel;
		name = next.destinationModel;
		after = Date.parse(next.createdAt);
	}
	return null;
}
