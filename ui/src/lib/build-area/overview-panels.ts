// Folders by what needs attention.

import type { GroupStatus } from '$lib/api';

/** Folders the Overview's Build status card shows at most; the catalog's folder view lists them all. */
export const FOLDER_ROWS = 8;

/** Whether a folder has failed, changed or behind nodes. */
export function needsAttention(g: GroupStatus): boolean {
	return g.failed > 0 || g.changed > 0 || g.behind > 0;
}

/** Folders by what needs attention: most failed, then most changed, then most behind, then largest, then by name. */
export function sortFolders(groups: readonly GroupStatus[]): GroupStatus[] {
	return [...groups].sort(
		(a, b) => b.failed - a.failed || b.changed - a.changed || b.behind - a.behind || b.total - a.total || a.group.localeCompare(b.group)
	);
}

/**
 * The Overview card's folders: at most `limit`, most urgent first, however many need attention (the
 * catalog's folder view lists them all), with how many there are and how many need attention.
 */
export function cappedFolders(groups: readonly GroupStatus[], limit = FOLDER_ROWS): { rows: GroupStatus[]; total: number; attention: number } {
	return { rows: sortFolders(groups).slice(0, limit), total: groups.length, attention: groups.filter(needsAttention).length };
}
