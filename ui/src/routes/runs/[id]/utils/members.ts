// Group member attempts: a member the group retried has later attempts as sibling job runs.

import type { Run } from '$lib/api';

/** How many member jobs of a group run the group retried. */
export function retriedMembers(children: readonly Run[]): number {
	return new Set(children.flatMap((child) => (child.memberAttempt && child.jobKey ? [child.jobKey] : []))).size;
}

/** A member run's attempt, for its row: `attempt 2`, `attempt 1 · retried` once a later attempt replaced it, or null for a member the group never retried. */
export function attemptLabel(run: Run, siblings: readonly Run[]): string | null {
	const replaced = siblings.some((sibling) => sibling.rerunOfRunId === run.id && sibling.parentRunId === run.parentRunId);
	if (!run.memberAttempt && !replaced) return null;
	const attempt = `attempt ${run.memberAttempt ?? 1}`;
	return replaced ? `${attempt} · retried` : attempt;
}

/**
 * The versions a group run's members started on, oldest first, when they started on more than one; empty
 * otherwise. A member that never started built nothing, so its version isn't counted.
 */
export function memberVersions(children: readonly Run[]): number[] {
	const started = children.flatMap((child) => (child.startedAt && child.snapshotGeneration !== null ? [child.snapshotGeneration] : []));
	const versions = [...new Set(started)].sort((a, b) => a - b);
	return versions.length > 1 ? versions : [];
}

/** `v41 and v42`, or `v41, v42 and v43`. */
export function versionsText(versions: readonly number[]): string {
	const named = versions.map((v) => `v${v}`);
	return named.length < 2 ? named.join('') : `${named.slice(0, -1).join(', ')} and ${named.at(-1)}`;
}

/** A started member's version for its row, `v42`, only when it differs from the version its group run started on. */
export function memberVersionTag(member: Run, group: Run | null): string | null {
	if (!group || !member.startedAt || member.snapshotGeneration === null || group.snapshotGeneration === null) return null;
	return member.snapshotGeneration === group.snapshotGeneration ? null : `v${member.snapshotGeneration}`;
}
