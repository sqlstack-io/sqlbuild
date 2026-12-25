// Labels, tones and small mappings for the BUILD area's vocabulary. Pure; no side effects.

import type {
	BuiltDefinition,
	CatalogNode,
	CheckAttachment,
	CheckThreshold,
	EvaluationMode,
	NodeBuild,
	NodeKind,
	RunScopePhase
} from '$lib/api';
import type { SqlVersion } from '$lib/sql/versions';
import { formatAgo, formatStamp } from '@sqlstack/ui-kit/time';
import { groupedCount } from '$lib/format/plural';
import { PYTHON_FOLDER, folderOfDir } from '$lib/project-layout';

export const nodeKindLabel: Record<NodeKind, string> = {
	source: 'Source',
	loader: 'Loader',
	seed: 'Seed',
	view: 'View',
	table: 'Table',
	incremental: 'Incremental',
	asset: 'Asset',
	udf: 'Function',
	table_fn: 'Table function'
};

export const nodeKindPlural: Record<NodeKind, string> = {
	source: 'Sources',
	loader: 'Loaders',
	seed: 'Seeds',
	view: 'Views',
	table: 'Tables',
	incremental: 'Incremental',
	asset: 'Assets',
	udf: 'Functions',
	table_fn: 'Table functions'
};

export const NODE_KINDS: NodeKind[] = ['source', 'loader', 'seed', 'view', 'table', 'incremental', 'asset', 'udf', 'table_fn'];

/** The Catalog's kind tabs: SQL kinds one by one, Python nodes together, and functions together. */
export type KindTab = 'source' | 'seed' | 'view' | 'table' | 'incremental' | 'python' | 'functions';

export const KIND_TABS: KindTab[] = ['source', 'seed', 'view', 'table', 'incremental', 'python', 'functions'];

export const PYTHON_KINDS: readonly NodeKind[] = ['asset', 'loader'];
export const FUNCTION_KINDS: readonly NodeKind[] = ['udf', 'table_fn'];

export function kindTabOf(kind: NodeKind): KindTab {
	if (PYTHON_KINDS.includes(kind)) return 'python';
	if (FUNCTION_KINDS.includes(kind)) return 'functions';
	return kind as KindTab;
}

export const kindTabLabel: Record<KindTab, string> = {
	source: 'Sources',
	seed: 'Seeds',
	view: 'Views',
	table: 'Tables',
	incremental: 'Incremental',
	python: 'Python',
	functions: 'Functions'
};

/** A tab from a link, which may name a kind, such as `loader`, or a tab, such as `python`. */
export function parseKindTab(value: string | null): KindTab | null {
	if (!value) return null;
	if ((KIND_TABS as string[]).includes(value)) return value as KindTab;
	return (NODE_KINDS as string[]).includes(value) ? kindTabOf(value as NodeKind) : null;
}

/** Icon key used by the lineage cards, from the node kind and materialization. */
export function nodeIconKey(node: Pick<CatalogNode, 'kind' | 'materialization'>): string {
	if (node.kind === 'incremental') return node.materialization?.includes('microbatch') ? 'microbatch' : node.materialization?.includes('merge') ? 'merge' : 'delete_insert';
	return node.kind;
}

/** `incremental · merge` style kind line, falling back to the node kind. */
export function kindLine(node: Pick<CatalogNode, 'kind' | 'materialization'>): string {
	return node.materialization ?? nodeKindLabel[node.kind].toLowerCase();
}

/**
 * The fields dagnet-ui's views draw a node by, from its kind, materialization and path: its kind line, its icon,
 * and its folder as the project layout groups it (`folderOfDir`): a model's folder below `sql/models/`, such as
 * `marts/core`, a source's file below `sql/`, such as `sources/orders`, or `python/exports` for a Python node.
 */
export function viewFields(node: Pick<CatalogNode, 'kind' | 'materialization' | 'path'>): Pick<CatalogNode, 'kindLine' | 'icon' | 'folder'> {
	return { kindLine: kindLine(node), icon: nodeIconKey(node), folder: folderOfNode(node) };
}

function folderOfNode({ kind, path }: Pick<CatalogNode, 'kind' | 'path'>): string {
	if (kind === 'source') return folderOfDir(path.replace(/\.[^./]+$/, '')) || 'sources';
	const slash = path.lastIndexOf('/');
	const folder = slash > 0 ? folderOfDir(path.slice(0, slash)) : '';
	if (folder) return folder;
	return kind === 'seed' ? 'seeds' : PYTHON_KINDS.includes(kind) ? PYTHON_FOLDER : FUNCTION_KINDS.includes(kind) ? 'functions' : 'models';
}

/** What a check looks at, as a short fact; `runScopePhaseHelp` says when. */
export const runScopePhaseLabel: Record<RunScopePhase, string> = {
	delta_and_final: 'Each batch + full table',
	final: 'Full table'
};

export const runScopePhaseHelp: Record<RunScopePhase, string> = {
	delta_and_final: "Each new batch is checked before it's written, then the whole table",
	final: 'Checked against the whole table after the build writes it'
};

/** How a check decides its result, as a short fact; `evaluationModeHelp` explains it. */
export const evaluationModeLabel: Record<EvaluationMode, string> = {
	violations: 'Any failing row',
	measurement: 'Measured value'
};

export const evaluationModeHelp: Record<EvaluationMode, string> = {
	violations: 'Fails when any row breaks the rule',
	measurement: 'Compares a measured value with thresholds'
};

export const attachmentLabel: Record<CheckAttachment, string> = {
	model: 'Model',
	source: 'Source',
	seed: 'Seed',
	end: 'End of run'
};

export function thresholdLabel(t: CheckThreshold): string {
	const value = Array.isArray(t.value) ? `${t.value[0]}–${t.value[1]}` : String(t.value);
	return `${t.level} ${t.operator} ${value}`;
}

/** A UUID's first block, or the random suffix of an `sqb` run id such as `20261107T061043Z_ea9122fb7f42`. */
export function shortRunId(id: string): string {
	const suffix = id.slice(id.lastIndexOf('_') + 1);
	return suffix.length > 12 ? suffix.slice(0, 8) : suffix;
}

/** "run-4f2a" for scheduler builds, "from the command line · 0f9a3c27" otherwise. */
export function buildSourceLabel(build: Pick<NodeBuild, 'runId' | 'fingerprintRunId'>): string {
	return build.runId ?? `CLI · ${shortRunId(build.fingerprintRunId)}`;
}

/** Versions for the SQL viewer's drift mode, newest first. */
export function sqlVersions(builds: BuiltDefinition[], now: number): SqlVersion[] {
	return builds.map((b, i) => ({
		id: i === 0 ? 'built' : b.build.fingerprintRunId,
		label: i === 0 ? 'Last build' : b.build.runId ? `Build ${b.build.runId}` : 'CLI build',
		detail: `${i === 0 || !b.build.runId ? `${buildSourceLabel(b.build)} · ` : ''}${formatAgo(b.build.builtAt, now)} · ${formatStamp(b.build.builtAt)}`,
		raw: b.raw,
		compiled: b.compiled
	}));
}

export function formatCredits(value: number): string {
	return `${value < 0.01 ? value.toFixed(4) : value.toFixed(3)} cr`;
}

export function formatNumber(value: number | null | undefined): string {
	return value == null ? '—' : groupedCount(value);
}

export { formatBytes } from '@sqlstack/ui-kit/counts';

export { formatMs } from '@sqlstack/ui-kit/time';

/** Relation as `DATABASE.SCHEMA.NAME`. */
export function relationName(relation: { database: string | null; schema: string; name: string } | null): string {
	if (!relation) return '—';
	return [relation.database, relation.schema, relation.name].filter(Boolean).join('.');
}

export { shortName } from '@sqlstack/dagnet-ui/discovered-labels';
