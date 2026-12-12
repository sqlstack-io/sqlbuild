// Where a node a run built went once it left the catalog, from the renames and moves the server recorded. Pure.

import type { MigrationEvent } from '$lib/api';
import { shortName } from '$lib/build-area/labels';

/**
 * The key of the catalog node that `key` became, following each recorded rename or move from its name (newest
 * first, as the server lists them) until one is in `listed`; null when none leads to a listed node.
 */
export function renamedTo(key: string, listed: { key: string }[], migrations: MigrationEvent[]): string | null {
	const kind = key.slice(0, key.indexOf(':') + 1);
	const keys = new Set(listed.map((n) => n.key));
	const seen = new Set<string>();
	for (let name = shortName(key); !seen.has(name); ) {
		seen.add(name);
		const next = migrations.find((m) => m.originModel === name && m.destinationModel !== name)?.destinationModel;
		if (!next) return null;
		if (keys.has(kind + next)) return kind + next;
		name = next;
	}
	return null;
}
