import { plural } from '@sqlstack/ui-kit/counts';
import { formatAgo } from '@sqlstack/ui-kit/time';
import type { RunStatus } from './run-status';

export type ChangeOp = 'added' | 'removed' | 'changed' | 'renamed';
export type NodeChangeGroup = { op: ChangeOp; prefix: string; count: number; noun: string };

export type NodeChange<Kind extends string = string> = {
	key: string;
	kind: Kind | null;
	op: ChangeOp;
	/** Renames: the previous key. */
	formerKey: string | null;
	/** Only the compiled output changed, e.g. through a macro or variable. */
	compiledOnly: boolean;
	detail: string;
	columns: { name: string; op: ChangeOp; detail: string }[];
};

export type RoleChange = {
	role: string;
	op: ChangeOp;
};

/** The environment fingerprint (lock file, Python and host versions) changed. */
export type EnvironmentChange = { before: string; after: string; detail: string };

/** When a snapshot was published. */
export type Publication = Pick<SnapshotChange, 'generation' | 'publishedAt'>;

export type SnapshotChange<Kind extends string = string, RunKind extends string = string> = {
	snapshotId: string;
	generation: number;
	previousGeneration: number | null;
	/** Null when the project was published from outside a git checkout. */
	gitRevision: string | null;
	gitDirty: boolean;
	gitAuthor: string | null;
	publishedAt: string;
	nodes: NodeChange<Kind>[];
	roles: RoleChange[];
	environment: EnvironmentChange | null;
	/** The first runs after the deploy, oldest first. */
	followingRuns: { id: string; jobKey: string | null; kind: RunKind; status: RunStatus; startedAt: string | null; queuedAt: string }[];
};

export const changeOpLabel: Record<ChangeOp, string> = {
	added: 'Added',
	removed: 'Removed',
	changed: 'Changed',
	renamed: 'Renamed'
};

export const changeOpTone: Record<ChangeOp, string> = {
	added: 'var(--sb-success)',
	removed: 'var(--sb-error)',
	changed: 'var(--sb-stale)',
	renamed: 'var(--primary)'
};

/** e.g. "3 nodes · 1 role · environment". */
export function summarizeChange(change: SnapshotChange): string {
	const parts: string[] = [];
	if (change.nodes.length) parts.push(plural(change.nodes.length, 'node'));
	if (change.roles.length) parts.push(plural(change.roles.length, 'role'));
	if (change.environment) parts.push('environment');
	return parts.length ? parts.join(' · ') : 'No definition changes';
}

/** A deploy lists its node changes one by one up to this many; more are counted by kind. */
export const NODE_LIST_LIMIT = 20;

/** Deploys that changed something the Recent changes panel shows. */
export const RECENT_DEPLOYS = 4;
/** Whether a deploy changed any definition: a node, a role or the environment. */
export function changedSomething(change: SnapshotChange): boolean {
	return change.nodes.length > 0 || change.roles.length > 0 || change.environment !== null;
}

/**
 * The newest deploys, newest first, up to and including the `limit`th one that changed something, so
 * deploys without changes between them are kept to be merged and never crowd out a real change.
 */
export function recentDeploys<T extends SnapshotChange>(changes: readonly T[], limit = RECENT_DEPLOYS): T[] {
	const taken: T[] = [];
	let changed = 0;
	for (const change of changes) {
		if (changed >= limit) break;
		taken.push(change);
		if (changedSomething(change)) changed += 1;
	}
	return taken;
}

export type RecentDeployRow =
	| { kind: 'deploy'; key: string; change: SnapshotChange }
	| { kind: 'quiet'; key: string; count: number; newestAt: string; oldestAt: string; changes: SnapshotChange[] };

/** Deploys newest first, with each run of deploys that changed nothing merged into one row. */
export function recentDeployRows(changes: readonly SnapshotChange[]): RecentDeployRow[] {
	const rows: RecentDeployRow[] = [];
	for (const change of changes) {
		if (changedSomething(change)) {
			rows.push({ kind: 'deploy', key: change.snapshotId, change });
			continue;
		}
		const last = rows.at(-1);
		if (last?.kind === 'quiet') {
			last.count += 1;
			last.oldestAt = change.publishedAt;
			last.changes.push(change);
		} else {
			rows.push({ kind: 'quiet', key: `quiet-${change.snapshotId}`, count: 1, newestAt: change.publishedAt, oldestAt: change.publishedAt, changes: [change] });
		}
	}
	return rows;
}

/** e.g. "3 deploys without changes · 7h–10h ago", or "1 deploy without changes · 2d ago". */
export function quietDeployLine(row: Extract<RecentDeployRow, { kind: 'quiet' }>, now: number): string {
	const newest = formatAgo(row.newestAt, now);
	const oldest = formatAgo(row.oldestAt, now);
	const when = newest === oldest ? newest : `${newest.replace(/ ago$/, '')}–${oldest}`;
	return `${plural(row.count, 'deploy')} without changes · ${when}`;
}

/** A commit hash as its first 7 characters; anything that isn't a full-length hash, such as a tag, as it is. */
export function shortRevision(revision: string): string {
	return /^[0-9a-f]{8,}$/i.test(revision) ? revision.slice(0, 7) : revision;
}
