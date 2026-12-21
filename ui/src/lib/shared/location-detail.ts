// The facts the location page's view reads, and its pure helpers.

export type LocationProcess = {
	id: string;
	lastSeenAt: string;
	/** `stale` once heartbeats stop; `gone` after deregistering. */
	state: 'live' | 'stale' | 'gone';
};

/** What the view shows of a location; a host's own location type adds to it. */
export type LocationFacts = {
	id: string;
	name: string;
	health: string;
	failedDeploy: { gitRevision: string | null; imageId: string | null; attemptedAt: string; error: string } | null;
	lastLoadError: string | null;
	instances: LocationProcess[];
	snapshot: { id: string; generation: number; gitRevision: string; gitDirty: boolean; gitAuthor: string; publishedAt: string } | null;
	/** Null for local processes; absent when the server doesn't report it. */
	imageId?: string | null;
	poolCapWarnings: { jobKey: string; kind: string; pool: string; amount: number; cap: number; message: string }[];
	releaseRefusal?: { refusedAt: string; reason: string } | null;
};

export type ProcessSummary = {
	/** Live processes, newest first. */
	live: LocationProcess[];
	/** The processes to list below the header line; empty when exactly one is running. */
	listed: LocationProcess[];
};

/**
 * One running process is the normal case and fits on the header line. Show a
 * list when none is running (the recent ones, to see when it stopped) or more
 * than one is (usually a deploy overlap while a new process loads).
 */
export function summariseProcesses(instances: readonly LocationProcess[]): ProcessSummary {
	const byStart = [...instances].sort((a, b) => b.lastSeenAt.localeCompare(a.lastSeenAt));
	const live = byStart.filter((i) => i.state === 'live');
	if (live.length === 1) return { live, listed: [] };
	return { live, listed: live.length > 1 ? live : byStart };
}

/** The first line of a load error, for a one-line summary. */
export function firstLine(text: string): string {
	return text.split('\n', 1)[0].trim();
}

/** Short image ID, e.g. `sha256:4be1c07d9a52` → `4be1c07`. */
export function shortImage(imageId: string | null): string {
	if (!imageId) return '—';
	return imageId.replace(/^sha256:/, '').slice(0, 7);
}
