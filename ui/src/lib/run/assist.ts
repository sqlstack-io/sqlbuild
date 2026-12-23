// SQLBuild's part of what the Plan page's command line suggests: the target's warehouses after `--warehouse`, which
// selector types each verb takes, and how it words a variable's sources and readers. `commandAssist` does the rest.

import { WITHHELD, type Capability, type EffectiveWarehouse, type LaunchVerb, type SelectionVocabulary, type SnapshotNode } from '$lib/api';
import { suggest, VALUES_OF } from '$lib/selection/suggest';
import { commandAssist, fromTitle, type AssistData as SharedAssistData, type Fact, type Item } from '@sqlstack/dagnet-ui/command-assist';
import { commandJob, parseCommand, selectorOf, type CommandParts } from './command';
import { flagSpec, verbSpec, VERBS } from './command-table';

export { applyItem, dayItem, FROM_COLOR, FROMS, fromLabel, fromTitle, spans, type Assist, type Fact, type From, type Item, type Note, type Row } from '@sqlstack/dagnet-ui/command-assist';

type VocabularyList = keyof Omit<SelectionVocabulary, 'snapshotId'>;

/** What the suggestions are drawn from besides the command table. */
export type AssistData = Omit<SharedAssistData<VocabularyList, Capability>, 'nodes'> & {
	nodes: readonly SnapshotNode[];
	/** The target's warehouse names, which `--warehouse` takes, and its effective warehouses. */
	warehouses?: { names: Readonly<Record<string, string>>; effective: readonly EffectiveWarehouse[] };
};

/** Verbs whose warehouse is the target's query warehouse; every other verb builds on its build warehouse. */
const QUERY_WAREHOUSE_VERBS: ReadonlySet<LaunchVerb> = new Set(['test', 'freshness', 'janitor']);
const GROUP_TAG: Record<string, string> = { build: 'Build default', query: 'Query default', sync: 'Sync default' };

/**
 * Whether a verb takes a selector type: `sqb` refuses `test:` outside build and test (S013), and `audit:` where
 * nothing runs audits (S010); on test an audit selects no tests, so it is not offered there either.
 */
function takesSelector(verb: LaunchVerb, type: string): boolean {
	if (type === 'test') return verb === 'build' || verb === 'test';
	if (type === 'audit') return verb === 'build' || verb === 'audit';
	return true;
}

/** The warehouse name the command runs on without `--warehouse`: its job's own, else the target's for the verb; none for a job group. */
function warehouseNow(parts: CommandParts, job: { job: string; group: boolean } | null, effective: readonly EffectiveWarehouse[]): string | null {
	if (job?.group) return null;
	const own = job && effective.find((w) => w.group === 'build' && w.job === job.job);
	return (own ?? effective.find((w) => !w.job && w.group === (QUERY_WAREHOUSE_VERBS.has(parts.verb) ? 'query' : 'build')))?.name ?? null;
}

function warehouseItem(name: string, warehouse: string, effective: readonly EffectiveWarehouse[], now: boolean, target: string): Item {
	const uses: Fact[] = [
		...effective.filter((w) => !w.job && w.name === name).map((w) => ({ text: GROUP_TAG[w.group] ?? w.group, from: 'target' as const, title: `${target} uses it for ${w.group} commands` })),
		...effective.filter((w) => w.job && w.name === name).map((w) => ({ text: `Job ${w.job}`, from: 'job' as const, title: `${w.job} names it as its own warehouse` }))
	];
	return { key: name, label: name, insert: name, now, facts: [{ text: warehouse, code: true, from: 'target', title: fromTitle('target', target) }], tags: uses, detail: [] };
}

export const { assist, refusedRange } = commandAssist<LaunchVerb, Capability, VocabularyList, AssistData>({
	binary: 'sqb',
	verbs: VERBS,
	verbSpec,
	flagSpec,
	parseCommand,
	commandJob,
	selectorOf,
	suggest,
	valuesOf: VALUES_OF,
	takesSelector,
	// Seeds and sources have vocabulary groups of their own.
	listedKinds: ['seed', 'source'],
	withheld: WITHHELD,
	variables: {
		projectFile: 'sqlbuild_project.toml',
		hiddenTitle: 'Needs view.sql',
		readUndeclared: 'Read in SQL, declared nowhere.',
		readers: (v, anyReaders) => [
			{ label: 'Used by', text: `${v.readBy} SQL ${v.readBy === 1 ? 'node' : 'nodes'}`, help: anyReaders ? `and ${anyReaders} Python ${anyReaders === 1 ? 'node' : 'nodes'} may read any variable` : undefined },
			{ label: 'Read as', text: `@@${v.name}`, code: true, help: 'In SQL' }
		]
	},
	valueFlags: [
		{
			flag: '--warehouse',
			gate: 'run.warehouse',
			list: (parts, job, data) => {
				if (!data.warehouses || !Object.keys(data.warehouses.names).length) return null;
				const { names, effective } = data.warehouses;
				const now = warehouseNow(parts, job, effective);
				const items = Object.keys(names)
					.sort((a, b) => Number(b === now) - Number(a === now) || a.localeCompare(b))
					.map((name) => warehouseItem(name, names[name], effective, name === now, data.target));
				return { title: `Warehouses on ${data.target}`, items, miss: (typed) => `No warehouse named \`${typed}\` on \`${data.target}\`` };
			},
			count: (data): Fact | null => {
				const warehouseCount = Object.keys(data.warehouses?.names ?? {}).length;
				return warehouseCount ? { text: `${warehouseCount} on ${data.target}`, from: 'target' as const } : null;
			},
			overrides: (job, data) => {
				const own = data.warehouses?.effective.find((w) => w.group === 'build' && w.job === job)?.name;
				return own ? `Overrides \`${job}\`’s warehouse \`${own}\`.` : null;
			}
		}
	]
});
