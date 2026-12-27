// Server selection evaluations, selector vocabularies and project variables, in the UI's shapes.

import type { components } from '$control/schema.d.ts';
import type { SelectionVariables, SelectionVocabulary, VocabularyEntry } from './types/operate';
export { toSelectionProblem } from '@sqlstack/dagnet-ui/selection/wire';
import { toSelectionProblem } from '@sqlstack/dagnet-ui/selection/wire';
export { toSelectionEvaluation } from '@sqlstack/dagnet-ui/selection/wire';
import { toSelectionEvaluation } from '@sqlstack/dagnet-ui/selection/wire';

type Wire = components['schemas'];

export function toSelectionVocabulary(wire: Wire['SelectionVocabulary']): SelectionVocabulary {
	const entries = (list: Wire['VocabularyEntry'][]): VocabularyEntry[] => list.map(({ value, count }) => ({ value, count }));
	return {
		snapshotId: wire.snapshot_id ?? null,
		tags: entries(wire.tags),
		paths: entries(wire.paths),
		jobs: entries(wire.jobs),
		jobGroups: entries(wire.job_groups ?? []),
		jobPaths: entries(wire.job_paths),
		sources: entries(wire.sources),
		seeds: entries(wire.seeds),
		kinds: entries(wire.kinds),
		audits: entries(wire.audits ?? [])
	};
}

/** A variable's value as `--vars` would take it: text as it is, anything else as JSON; a withheld one stays `[REDACTED]`. */
const valueText = (value: unknown): string => (typeof value === 'string' ? value : JSON.stringify(value));

export function toSelectionVariables(wire: Wire['SelectionVariables']): SelectionVariables {
	const text = (value: unknown) => (value === null || value === undefined ? null : valueText(value));
	return {
		snapshotId: wire.snapshot_id ?? null,
		anyReaders: wire.any_readers,
		variables: wire.variables.map((v) => ({
			name: v.name,
			declared: v.declared,
			description: v.description ?? null,
			allowed: v.allowed ? v.allowed.map(valueText) : null,
			projectDefault: text(v.project_default),
			targetValue: text(v.target_value),
			jobs: v.jobs.map((j) => ({ job: j.job, value: valueText(j.value) })),
			readBy: v.read_by
		}))
	};
}
