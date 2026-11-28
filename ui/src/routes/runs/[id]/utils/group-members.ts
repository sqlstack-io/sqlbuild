// MOCK-UP (mock/group-run-ui): a group run's members as the job rail, the status table and the timeline
// show them: their run, counts by state, span and first failure, failed first, then running. Pure.

import type { Run, RunEdge, RunNode } from '$lib/api';

export type MemberCounts = { built: number; failed: number; skipped: number; waiting: number; running: number; total: number };

export type MemberSummary = {
	run: Run;
	key: string;
	counts: MemberCounts;
	/** Ms since the epoch; null before it starts. */
	start: number | null;
	end: number | null;
	/** The first failed node's message, cut to its first clause. */
	firstError: string | null;
	/** What a queued member waits for: the members it needs that haven't ended. */
	waitingFor: string[];
	nodes: RunNode[];
};

/** Failed first, then running, then those that ended, then those still queued. */
export const statusRank = (s: Run['status']): number => (s === 'failed' || s === 'presumed_failed' ? 0 : s === 'running' || s === 'launched' || s === 'unresponsive' ? 1 : s === 'queued' ? 3 : 2);

export function countNodes(nodes: RunNode[]): MemberCounts {
	const c: MemberCounts = { built: 0, failed: 0, skipped: 0, waiting: 0, running: 0, total: nodes.length };
	for (const n of nodes) {
		if (n.status === 'success' || n.status === 'warn') c.built++;
		else if (n.status === 'failed') c.failed++;
		else if (n.status === 'running') c.running++;
		else if (n.status === 'pending') c.waiting++;
		else c.skipped++;
	}
	return c;
}

/** One summary per member run, failed first, then running, queued, and the rest by when they started. */
export function memberSummaries(children: Run[], nodes: RunNode[], edges: RunEdge[]): MemberSummary[] {
	const byRun = new Map<string, RunNode[]>();
	for (const n of nodes) (byRun.get(n.runId) ?? byRun.set(n.runId, []).get(n.runId)!).push(n);
	const memberOfNode = new Map(nodes.map((n) => [n.nodeKey, n.runId]));
	const runOf = new Map(children.map((c) => [c.id, c]));
	return children
		.map((run): MemberSummary => {
			const own = byRun.get(run.id) ?? [];
			const failed = own.find((n) => n.status === 'failed');
			const upstreamRuns = new Set(edges.filter((e) => memberOfNode.get(e.to) === run.id && memberOfNode.get(e.from) !== run.id).map((e) => memberOfNode.get(e.from)!));
			return {
				run,
				key: run.jobKey ?? run.id,
				counts: countNodes(own),
				start: run.startedAt ? Date.parse(run.startedAt) : null,
				end: run.endedAt ? Date.parse(run.endedAt) : null,
				firstError: failed?.errorMessage?.split(/[:.](\s|$)/)[0] ?? null,
				waitingFor: run.status === 'queued' ? [...upstreamRuns].map((id) => runOf.get(id)).filter((r) => r && !r.endedAt).map((r) => r!.jobKey ?? r!.id) : [],
				nodes: own
			};
		})
		.sort((a, b) => statusRank(a.run.status) - statusRank(b.run.status) || (b.end ?? 0) - (a.end ?? 0) || (a.start ?? Infinity) - (b.start ?? Infinity) || a.key.localeCompare(b.key));
}

/** A short span: 42s, 6m 12s, 1h 04m. */
export function spanText(ms: number): string {
	const s = Math.max(0, Math.round(ms / 1000));
	if (s < 60) return `${s}s`;
	if (s < 3600) return `${Math.floor(s / 60)}m ${String(s % 60).padStart(2, '0')}s`;
	return `${Math.floor(s / 3600)}h ${String(Math.floor((s % 3600) / 60)).padStart(2, '0')}m`;
}

/** "214 built · 3 failed · 12 running", leaving out what is zero; waiting only while the member runs. */
export function countsText(c: MemberCounts, live: boolean): string {
	const parts = [c.built && `${c.built.toLocaleString('en')} built`, c.failed && `${c.failed} failed`, c.running && `${c.running} running`, c.skipped && `${c.skipped} skipped`, live && c.waiting && `${c.waiting.toLocaleString('en')} waiting`].filter(Boolean);
	return parts.length ? parts.join(' · ') : `${c.total.toLocaleString('en')} nodes`;
}

/**
 * What needs a look in a member: its running and failed nodes, and the nodes that could run now (everything
 * they read has finished) but are held for a free slot. The rest fold into one "built" row.
 */
export function attentionNodes(member: MemberSummary, edges: RunEdge[]): { running: RunNode[]; failed: RunNode[]; ready: RunNode[]; built: RunNode[]; other: RunNode[] } {
	const status = new Map(member.nodes.map((n) => [n.nodeKey, n.status]));
	const ups = new Map<string, string[]>();
	for (const e of edges) if (status.has(e.to)) (ups.get(e.to) ?? ups.set(e.to, []).get(e.to)!).push(e.from);
	const live = member.run.status === 'running';
	const out = { running: [] as RunNode[], failed: [] as RunNode[], ready: [] as RunNode[], built: [] as RunNode[], other: [] as RunNode[] };
	for (const n of member.nodes) {
		if (n.status === 'running') out.running.push(n);
		else if (n.status === 'failed') out.failed.push(n);
		else if (n.status === 'success' || n.status === 'warn') out.built.push(n);
		else if (live && n.status === 'pending' && (ups.get(n.nodeKey) ?? []).every((u) => !status.has(u) || ['success', 'warn'].includes(status.get(u)!))) out.ready.push(n);
		else out.other.push(n);
	}
	return out;
}
