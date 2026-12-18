// Mock authorizer: resolves assignments → roles → grants → scopes the way the
// server does, so role assignments can check what the giver holds. Pure functions over the
// mock platform data.

import type {
	AccessGrantPath,
	AccessQuery,
	Account,
	BuiltInRole,
	Capability,
	Location,
	RoleAssignment,
	RoleDefinition,
	RoleGrant,
	SelectorMatch
} from '../types';
import { CAPABILITIES } from '../types';
import { ROLE_CAPABILITIES, SHOP_LOCATIONS } from './fixtures';
import { jobDef, jobNodes } from './operate';
import { resolveSelection } from './operate-graph';

export const ADMIN_ONLY: readonly Capability[] = ['location.manage', 'user.manage', 'role.assign', 'audit.view'];

/** Nodes that started matching a selector in the last 7 days (mock history). */
const RECENTLY_MATCHED: Record<string, string[]> = {
	'tag:finance': ['revenue_report']
};

export type AccessData = {
	roles: RoleDefinition[];
	assignments: RoleAssignment[];
	accounts: Account[];
	locations: Location[];
};

/** A grant as the authorizer sees it: a selector (null = every node) and its actions. */
type ResolvedGrant = { selector: string | null; permissions: Capability[]; via: 'base' | 'addition'; baseRole: BuiltInRole | null };

/** Nodes a selector matches; commas intersect. */
export function selectorNodes(selector: string): string[] {
	const parts = selector.split(',').map((p) => p.trim()).filter(Boolean);
	let nodes: string[] | null = null;
	for (const part of parts) {
		const hit = resolveSelection([part]).nodes;
		nodes = nodes === null ? hit : nodes.filter((n) => hit.includes(n));
	}
	return nodes ?? [];
}

/** Nodes a request's subject stands for: a job's write set, a selector's matches, or one node. */
export function subjectNodes(subject: string): string[] {
	if (jobDef(subject)) return jobNodes(subject);
	if (subject.includes(',')) return selectorNodes(subject);
	const resolved = resolveSelection([subject]);
	return resolved.unknown.length ? [] : resolved.nodes;
}

export function roleAvailableAt(role: RoleDefinition, locationId: string): boolean {
	return role.source !== 'project' || SHOP_LOCATIONS.includes(locationId);
}

export function baseGrantsOf(role: RoleDefinition): RoleGrant[] {
	return role.extends ? [{ nodes: ['*'], permissions: [...ROLE_CAPABILITIES[role.extends]] }] : [];
}

function resolvedGrants(role: RoleDefinition, extra: RoleGrant[] = []): ResolvedGrant[] {
	const out: ResolvedGrant[] = [];
	const builtIn = role.source === 'built_in';
	for (const g of baseGrantsOf(role)) out.push({ selector: null, permissions: g.permissions, via: 'base', baseRole: role.extends });
	for (const g of [...role.grants, ...extra]) {
		const permissions = builtIn ? g.permissions : g.permissions.filter((p) => !ADMIN_ONLY.includes(p));
		for (const selector of g.nodes) {
			out.push({ selector: selector === '*' ? null : selector, permissions, via: builtIn ? 'base' : 'addition', baseRole: builtIn ? (role.name as BuiltInRole) : role.extends });
		}
	}
	return out;
}

/** Whether a grant's selector covers the subject (null subject = the whole location). */
function covers(selector: string | null, subject: string | null): boolean {
	if (selector === null) return true;
	if (subject === null) return false;
	if (selector === subject) return true;
	const wanted = subjectNodes(subject);
	if (!wanted.length) return false;
	const reach = selectorNodes(selector);
	return wanted.every((n) => reach.includes(n));
}

function appliesAt(a: RoleAssignment, locationId: string): boolean {
	return a.scope.locationId === null || a.scope.locationId === locationId;
}

function locationName(data: AccessData, locationId: string | null): string {
	if (locationId === null) return 'every location';
	return data.locations.find((l) => l.id === locationId)?.name ?? locationId;
}

function label(action: Capability): string {
	return PLAIN[action];
}

/** Server-side wording for summaries; the UI uses its own permission catalog. */
const PLAIN: Record<Capability, string> = {
	view: 'see jobs, runs and results',
	'view.sql': 'see SQL',
	'view.evidence': 'see sample rows',
	'job.run': 'run jobs',
	'run.cancel': 'cancel runs',
	'run.rerun': 'rerun runs',
	'run.rewrite_history': 'full refresh or reprocess past data',
	'run.prioritise': 'run ahead of the queue',
	'run.warehouse': 'choose the warehouse a run uses',
	'run.vars': 'set variables for a run',
	'run.load': 'load sources on request',
	'run.clone': 'clone from another target on request',
	'run.janitor': 'clean up a target on request',
	'trigger.toggle': 'pause and resume schedules and sensors',
	'sensor.reset_cursor': 'reset where a sensor is up to',
	'run.adhoc': 'run sqb commands on any selection of nodes',
	'connection.test': 'test warehouse connections',
	'location.republish': 'republish locations',
	'plan.preview': 'preview build plans',
	'location.manage': 'manage locations',
	'user.manage': 'manage people',
	'role.assign': 'give roles',
	'audit.view': 'see the audit log'
};

function roleOf(data: AccessData, name: string): RoleDefinition | undefined {
	return data.roles.find((r) => r.name === name);
}

/** Chains that allow `query` for one account, ignoring the account's status. */
function chains(data: AccessData, query: AccessQuery, extra?: { role: string; grants: RoleGrant[] }): AccessGrantPath[] {
	const out: AccessGrantPath[] = [];
	for (const a of data.assignments) {
		if (a.principal.name !== query.principal || a.stale || !appliesAt(a, query.locationId)) continue;
		const role = roleOf(data, a.role);
		if (!role || !roleAvailableAt(role, query.locationId)) continue;
		const grants = resolvedGrants(role, extra?.role === role.name ? extra.grants : []);
		const hit = grants.find((g) => g.permissions.includes(query.action) && covers(g.selector, query.subject));
		if (hit) {
			out.push({
				assignmentId: a.id,
				assignmentSource: a.source,
				ssoGroup: a.ssoGroup,
				definedIn: a.definedIn,
				scope: a.scope,
				role: role.name,
				via: hit.via,
				baseRole: hit.baseRole,
				selector: hit.selector
			});
		}
	}
	return out;
}

export function allows(data: AccessData, query: AccessQuery): boolean {
	const account = data.accounts.find((a) => a.name === query.principal);
	return !!account && !account.disabled && chains(data, query).length > 0;
}

export function selectorMatches(role: RoleDefinition): SelectorMatch[] {
	const selectors = [...new Set(role.grants.flatMap((g) => g.nodes).filter((n) => n !== '*'))];
	return selectors.map((selector) => {
		const nodes = selectorNodes(selector);
		const recent = selector.split(',').flatMap((part) => RECENTLY_MATCHED[part.trim()] ?? []);
		return { selector, nodes, newSinceLastWeek: nodes.filter((n) => recent.includes(n)) };
	});
}

export function recentlyMatchedCount(role: RoleDefinition): number {
	return new Set(selectorMatches(role).flatMap((m) => m.newSinceLastWeek)).size;
}

/** The role as written in its policy file or the server config. */
export function definitionText(role: RoleDefinition, grants: RoleGrant[] = role.grants): string {
	if (role.source === 'built_in') {
		return [`# Built in; not defined in a file.`, `# ${role.name}: ${role.description}`, `permissions = [${grants.flatMap((g) => g.permissions).map((p) => `"${p}"`).join(', ')}]`].join('\n');
	}
	const lines = [`[roles.${role.name}]`, `description = "${role.description}"`];
	if (role.extends) lines.push(`extends = "${role.extends}"`);
	lines.push('grants = [');
	for (const g of grants) lines.push(`  { nodes = [${g.nodes.map((n) => `"${n}"`).join(', ')}], permissions = [${g.permissions.map((p) => `"${p}"`).join(', ')}] },`);
	lines.push(']');
	return lines.join('\n');
}

const RANK: Record<BuiltInRole, number> = { viewer: 0, operator: 1, developer: 2, admin: 3 };

/** For "highest role": built-in rank, with custom roles just above their base. */
export function roleRank(role: RoleDefinition | undefined): number {
	if (!role) return -1;
	if (role.source === 'built_in') return RANK[role.name as BuiltInRole] ?? 0;
	return (role.extends ? RANK[role.extends] : 0) + 0.5;
}

/** Which of the role's actions (with selectors) the account doesn't hold in the scope. */
export function missingForGrant(data: AccessData, principal: string, role: RoleDefinition, locationIds: string[]): { action: Capability; selector: string | null; locationId: string }[] {
	const missing: { action: Capability; selector: string | null; locationId: string }[] = [];
	for (const locationId of locationIds) {
		if (!roleAvailableAt(role, locationId)) continue;
		for (const g of resolvedGrants(role)) {
			for (const action of g.permissions) {
				if (!allows(data, { principal, action, locationId, subject: g.selector })) missing.push({ action, selector: g.selector, locationId });
			}
		}
	}
	return missing;
}

export function plainAction(action: Capability): string {
	return label(action);
}
