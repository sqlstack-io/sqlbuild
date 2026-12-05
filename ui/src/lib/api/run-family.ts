import type { components } from '$control/schema.d.ts';

type Wire = components['schemas'];

/** A run page's family of runs (the run, its group run, member runs, the run it reruns and its reruns) as last read, and the version it is at. */
export type HeldFamily = { version: number | null; ids: readonly string[]; runs: Map<string, Wire['RunRecord']> };

export const heldFamily = (): HeldFamily => ({ version: null, ids: [], runs: new Map() });

/**
 * Applies `answer` to `held` in place: a full answer replaces every run held, any other replaces the runs it carries
 * and drops those no longer in the family. False when the family names a run neither held nor carried, which the
 * server never answers; `held` is then left as it was.
 */
export function applyRunFamily(held: HeldFamily, answer: Wire['RunFamily']): boolean {
	const carried = new Map(answer.runs.map((r) => [r.run_id, r]));
	if (!answer.full && answer.run_ids.some((id) => !carried.has(id) && !held.runs.has(id))) return false;
	const runs = new Map<string, Wire['RunRecord']>();
	for (const id of answer.run_ids) runs.set(id, carried.get(id) ?? held.runs.get(id)!);
	held.runs = runs;
	held.ids = answer.run_ids;
	held.version = answer.version;
	return true;
}

/** The family's runs, newest first, as the server lists them. */
export const familyWires = (held: HeldFamily): Wire['RunRecord'][] => held.ids.map((id) => held.runs.get(id)!);
