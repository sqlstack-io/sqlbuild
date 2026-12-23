// A job group's waits between its member jobs: which are direct, which follow from others, and the node-level
// reasons behind each. Pure; no side effects.

/** One node-level link: `from` feeds `to`. */
export type NodeLink = { from: string; to: string };

/** One reason a member waits: `fromNode` of `upstreamJob` feeds its `toNode`, directly or through nodes no member selects. */
export type WaitReason = { upstreamJob: string; fromNode: string; toNode: string };

export type JobGroupMember = {
	jobKey: string;
	/** Jobs this member waits for, from lineage; null where the cause isn't reported. */
	upstream: { jobKey: string; source: 'lineage' | null }[];
	/** Position in the derived order; members in the same stage run side by side. */
	stage: number;
	/** Node-level reasons for its waits, as the snapshot records them; every member's is empty in a snapshot published before they were recorded. */
	reasons: WaitReason[];
	/** The time of day, in its zone, when it starts whether or not the jobs it waits for have ended, in a group run a schedule or sensor starts; absent or null when it always waits. */
	startBy?: { time: string; timezone: string } | null;
	/** The time of day, in its zone, it doesn't start before in a group run a schedule or sensor starts; absent or null when it has none. */
	notBefore?: { time: string; timezone: string } | null;
	/** Members upstream of it by lineage that it doesn't wait for (`wait_for = { exclude }`); `reasons` names their links too. */
	notWaitedFor?: string[];
};

export const pairKey = (upstream: string, member: string) => `${upstream}>${member}`;

/** Each member's waits within the group, without repeats or waits on itself. */
export function waitsWithin(members: readonly JobGroupMember[]): Map<string, string[]> {
	const known = new Set(members.map((m) => m.jobKey));
	return new Map(members.map((m) => [m.jobKey, [...new Set(m.upstream.map((u) => u.jobKey))].filter((k) => known.has(k) && k !== m.jobKey)]));
}

/**
 * The edges no path through the other edges implies, in their order. Each implied edge is dropped in
 * turn, so what stays still joins everything the input joined, even round a cycle; `droppable` says
 * which edges may go at all. On a graph without cycles this is its transitive reduction.
 */
export function transitiveReduction<E extends { source: string; target: string }>(edges: readonly E[], droppable: (e: E) => boolean = () => true): E[] {
	const kept = new Set(edges.map((_, i) => i));
	const out = Map.groupBy(edges.keys(), (i) => edges[i].source);
	const reaches = (from: string, to: string, skip: number) => {
		const seen = new Set([from]);
		const stack = [from];
		while (stack.length) {
			for (const i of out.get(stack.pop()!) ?? []) {
				if (i === skip || !kept.has(i)) continue;
				const next = edges[i].target;
				if (next === to) return true;
				if (!seen.has(next)) {
					seen.add(next);
					stack.push(next);
				}
			}
		}
		return false;
	};
	for (const [i, e] of edges.entries()) if (e.source !== e.target && droppable(e) && reaches(e.source, e.target, i)) kept.delete(i);
	return edges.filter((_, i) => kept.has(i));
}

/**
 * Each member's waits split in two: `direct`, the waits drawn, and `implied`, the waits that follow
 * from them through other members (A waits for B and B for C, so A's wait for C is implied). The
 * server lists every wait, implied ones too; drawing those turns a large group into a tangle.
 */
export function directWaits(members: readonly JobGroupMember[]): { direct: Map<string, string[]>; implied: Map<string, string[]> } {
	const known = directOf.get(members);
	if (known) return known;
	const waits = waitsWithin(members);
	const all = [...waits].flatMap(([member, ups]) => ups.map((up) => ({ source: up, target: member })));
	const kept = new Set(transitiveReduction(all).map((e) => pairKey(e.source, e.target)));
	const direct = new Map<string, string[]>();
	const implied = new Map<string, string[]>();
	for (const [member, ups] of waits) {
		direct.set(member, ups.filter((up) => kept.has(pairKey(up, member))));
		implied.set(member, ups.filter((up) => !kept.has(pairKey(up, member))));
	}
	directOf.set(members, { direct, implied });
	return { direct, implied };
}
/** `directWaits` by members list: a live run draws its graph again on every update, its members unchanged. */
const directOf = new WeakMap<readonly JobGroupMember[], ReturnType<typeof directWaits>>();

/** Every member each member waits for, directly or through others, and every member waiting for it. */
export function memberReach(members: readonly JobGroupMember[]): { up: Map<string, Set<string>>; down: Map<string, Set<string>> } {
	const waits = waitsWithin(members);
	const after = new Map<string, string[]>();
	for (const [member, ups] of waits) for (const up of ups) after.set(up, [...(after.get(up) ?? []), member]);
	const closure = (start: string, next: (k: string) => string[]) => {
		const seen = new Set<string>();
		const stack = [...next(start)];
		while (stack.length) {
			const k = stack.pop()!;
			if (seen.has(k) || k === start) continue;
			seen.add(k);
			stack.push(...next(k));
		}
		return seen;
	};
	const keys = [...waits.keys()];
	return {
		up: new Map(keys.map((k) => [k, closure(k, (x) => waits.get(x) ?? [])])),
		down: new Map(keys.map((k) => [k, closure(k, (x) => after.get(x) ?? [])]))
	};
}

/**
 * Why each member waits for another, node by node, as the server publishes it (`reasons`), keyed
 * by `pairKey` like `memberLinks`; a wait with none is direct with no lineage, such as an ordering.
 * Null when no member has a reason: a snapshot published before reasons were recorded sends every
 * member's list empty, which can't be told from a group whose waits are all orderings, so the page
 * works the reasons out from lineage instead (`memberLinks`), which finds none for the latter too.
 */
export function publishedLinks(members: readonly JobGroupMember[]): Map<string, NodeLink[]> | null {
	if (!members.some((m) => m.reasons.length)) return null;
	const links = new Map<string, NodeLink[]>();
	for (const [jobKey, waits] of waitsWithin(members)) for (const upstream of waits) links.set(pairKey(upstream, jobKey), []);
	for (const m of members) {
		for (const r of m.reasons) {
			const key = pairKey(r.upstreamJob, m.jobKey);
			if (!links.has(key)) continue;
			links.get(key)!.push({ from: r.fromNode, to: r.toNode });
		}
	}
	return links;
}

/**
 * The links of each member to the upstream members it doesn't wait for (`wait_for = { exclude }`), node by node,
 * keyed by `pairKey`: the lineage is real, so it is drawn, but the member reads their last output.
 */
export function notWaitedLinks(members: readonly JobGroupMember[]): Map<string, NodeLink[]> {
	const links = new Map<string, NodeLink[]>();
	for (const m of members) {
		const excluded = new Set(m.notWaitedFor ?? []);
		for (const upstream of excluded) links.set(pairKey(upstream, m.jobKey), []);
		for (const r of m.reasons) if (excluded.has(r.upstreamJob)) links.get(pairKey(r.upstreamJob, m.jobKey))!.push({ from: r.fromNode, to: r.toNode });
	}
	return links;
}

/**
 * A member's waits with their node-level reasons, capped at `max` reasons each; `more` counts the
 * rest. Direct waits come first; an implied wait names `through`, the direct wait it comes after.
 */
export function waitReasons(
	jobKey: string,
	members: readonly JobGroupMember[],
	links: ReadonlyMap<string, NodeLink[]>,
	max = 5
): { upstream: string; reasons: NodeLink[]; more: number; through?: string }[] {
	const { direct, implied } = directWaits(members);
	const { up } = memberReach(members);
	const reasons = (upstream: string) => {
		const all = links.get(pairKey(upstream, jobKey)) ?? [];
		return { upstream, reasons: all.slice(0, max), more: Math.max(0, all.length - max) };
	};
	const mine = direct.get(jobKey) ?? [];
	return [...mine.map(reasons), ...(implied.get(jobKey) ?? []).map((upstream) => ({ ...reasons(upstream), through: mine.find((d) => up.get(d)?.has(upstream)) }))];
}
