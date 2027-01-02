// SQLBuild's plan sections as the plan index and its totals read them (@sqlstack/dagnet-ui/plan-index.ts): each
// section's group, its rows in words, whether they link to the catalog, and whether they count as nodes
// the build runs. The totals count a node once:
// - each model is in exactly one model section (by its plan reason), each seed in one seed section;
// - "Unchanged" models (routine_models) still build: a table is rebuilt, an incremental runs, and under
//   `--changed` only those `--changed` runs are listed there; what it skips is `unchanged`;
// - migrations, column migrations, table type conversions and retention are steps on models that are
//   already counted in a model section, so the "Renames and migrations" group counts renamed models as
//   its nodes and the rest as migration steps; a rename's own migration is not a step, as the renamed
//   model's row says it;
// - functions are not nodes the build runs, so their sections count no nodes;
// - loads and Python nodes run; `--changed` decides only models and seeds.

import type { PlanPageSection } from '$lib/api';
import type { PlanSectionSpec } from '@sqlstack/dagnet-ui/plan-index';

/** The plan's groups in plan order; the index sorts them under Will run and Won't run. */
export type PlanGroupKey = 'errors' | 'window' | 'full_refresh' | 'changed' | 'renames' | 'first_run' | 'loads' | 'python' | 'held_back' | 'warnings' | 'notes' | 'unchanged' | 'skipped';

export const GROUPS: [PlanGroupKey, string][] = [
	['errors', 'Planning failed'],
	['window', 'Window before cursor_start'],
	['full_refresh', 'Full refresh'],
	['changed', 'Changed'],
	['renames', 'Renames and migrations'],
	['first_run', 'First run'],
	['loads', 'Sources to load'],
	['python', 'Python'],
	['held_back', 'Held back'],
	['warnings', 'Warnings'],
	['notes', 'Notes'],
	['unchanged', 'Unchanged'],
	['skipped', 'Skipped by --changed']
];

/** Every plan section a server summary counts, in plan order. */
export const SECTIONS: PlanSectionSpec<PlanPageSection, PlanGroupKey>[] = [
	{ section: 'planning_error', group: 'errors', counts: 'wont' },
	{ section: 'window_before_cursor_start', group: 'window', counts: 'wont' },
	{ section: 'full_refresh', group: 'full_refresh', linked: true, counts: 'run' },
	{ section: 'query_changed', group: 'changed', changeKind: 'query', linked: true, counts: 'run' },
	{ section: 'function_changed', group: 'changed', changeKind: 'function', linked: true, counts: 'run' },
	{ section: 'config_changed', group: 'changed', changeKind: 'config', linked: true, counts: 'run' },
	{ section: 'schema_changed', group: 'changed', changeKind: 'schema', linked: true, counts: 'run' },
	{ section: 'first_run', group: 'first_run', linked: true, counts: 'run' },
	{ section: 'renamed', group: 'renames', word: 'renamed', linked: true, counts: 'run' },
	{ section: 'routine_models', group: 'unchanged', word: 'models', linked: true, counts: 'run' },
	{ section: 'migrations', group: 'renames', word: 'migrations', linked: true },
	{ section: 'column_migrations', group: 'renames', word: 'column migrations', linked: true },
	{ section: 'table_type_conversions', group: 'renames', word: 'table type changes', linked: true },
	{ section: 'retention', group: 'renames', word: 'retention', linked: true },
	{ section: 'loader_reloads', group: 'loads', word: 'loader reloads', counts: 'run' },
	{ section: 'loader_loads', group: 'loads', word: 'loader loads', counts: 'run' },
	{ section: 'source_reloads', group: 'loads', word: 'source reloads', counts: 'run' },
	{ section: 'source_loads', group: 'loads', word: 'source loads', counts: 'run' },
	{ section: 'load_reloads', group: 'loads', word: 'reloads', singular: 'reload', counts: 'run' },
	{ section: 'loads', group: 'loads', word: 'loads', singular: 'load', counts: 'run' },
	{ section: 'changed_functions', group: 'changed', changeKind: 'function', lists: 'function' },
	{ section: 'functions', group: 'unchanged', word: 'functions', lists: 'function' },
	{ section: 'first_run_seeds', group: 'first_run', word: 'seeds', singular: 'seed', counts: 'run' },
	{ section: 'changed_seeds', group: 'changed', word: 'seeds', singular: 'seed', counts: 'run' },
	{ section: 'unchanged_seeds', group: 'unchanged', word: 'seeds', singular: 'seed', counts: 'run' },
	{ section: 'python_nodes', group: 'python', counts: 'run' },
	{ section: 'held_back', group: 'held_back', linked: true, counts: 'wont' },
	{ section: 'unchanged', group: 'skipped', linked: true, counts: 'wont' },
	{ section: 'warnings', group: 'warnings' },
	{ section: 'notes', group: 'notes' }
];

/** The totals' parts in the order they read, each the sections it counts and the group it opens. */
export const PARTS: { key: string; group: PlanGroupKey; label: string; sections: PlanPageSection[] }[] = [
	{ key: 'full_refresh', group: 'full_refresh', label: 'full refresh', sections: ['full_refresh'] },
	{ key: 'changed', group: 'changed', label: 'changed', sections: ['query_changed', 'function_changed', 'config_changed', 'schema_changed', 'changed_seeds'] },
	{ key: 'renamed', group: 'renames', label: 'renamed', sections: ['renamed'] },
	{ key: 'first_run', group: 'first_run', label: 'first run', sections: ['first_run', 'first_run_seeds'] },
	{ key: 'loads', group: 'loads', label: 'loads', sections: ['loader_reloads', 'loader_loads', 'source_reloads', 'source_loads', 'load_reloads', 'loads'] },
	{ key: 'python', group: 'python', label: 'Python', sections: ['python_nodes'] },
	{ key: 'unchanged', group: 'unchanged', label: 'unchanged', sections: ['routine_models', 'unchanged_seeds'] },
	{ key: 'errors', group: 'errors', label: 'planning failed', sections: ['planning_error'] },
	{ key: 'window', group: 'window', label: 'before cursor_start', sections: ['window_before_cursor_start'] },
	{ key: 'held_back', group: 'held_back', label: 'held back', sections: ['held_back'] },
	{ key: 'skipped', group: 'skipped', label: 'skipped by --changed', sections: ['unchanged'] }
];
