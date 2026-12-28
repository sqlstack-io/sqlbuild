// Plain-language names and risk tags for every action the server checks.
// Shared by the admin pages, the access checker, the audit log and the
// "Requires …" hints on gated controls.

import { CAPABILITIES, type AuditEntry, type Capability, type PermissionRisk } from '$lib/api';

export type PermissionInfo = {
	/** Short plain name, e.g. "Run jobs". */
	label: string;
	/** One sentence on what it allows. */
	description: string;
	risk: PermissionRisk;
};

export const PERMISSIONS: Record<Capability, PermissionInfo> = {
	view: { label: 'See jobs, runs and results', description: 'Browse lineage, the catalog, runs, checks and triggers.', risk: 'read' },
	'view.sql': { label: 'See SQL', description: 'Read model SQL and the statements runs sent to the warehouse.', risk: 'read' },
	'view.evidence': { label: 'See sample rows', description: 'Open the sample and failing rows stored with check results. Every read is audited.', risk: 'read' },
	'job.run': { label: 'Run jobs', description: 'Start a declared job or group.', risk: 'operate' },
	'run.cancel': { label: 'Cancel runs', description: 'Stop a queued or running run.', risk: 'operate' },
	'run.rerun': { label: 'Rerun runs', description: 'Run a finished run again, in full or from where it failed.', risk: 'operate' },
	'run.rewrite_history': {
		label: 'Full refresh or reprocess past data',
		description: 'Rebuild tables from scratch or reprocess earlier periods, replacing data already built.',
		risk: 'changes_data'
	},
	'run.prioritise': { label: 'Put runs ahead of the queue', description: 'Start or rerun a run with a priority above 0, so it is claimed before waiting runs.', risk: 'operate' },
	'run.warehouse': { label: 'Choose a run’s warehouse', description: 'Start an ad-hoc run on another warehouse configured for the target, which can change cost and speed.', risk: 'operate' },
	'run.vars': { label: 'Set variables for a run', description: 'Start an ad-hoc run with --vars, which compiles different SQL than the published project.', risk: 'changes_data' },
	'run.load': { label: 'Load sources on request', description: 'Start an ad-hoc load, or a build with --load or --reload, which runs source loaders against the warehouse.', risk: 'changes_data' },
	'run.clone': { label: 'Clone from another target on request', description: 'Start an ad-hoc clone, which replaces relations in this target with copies from another target.', risk: 'changes_data' },
	'run.janitor': { label: 'Clean up a target on request', description: 'Start an ad-hoc janitor run, which archives and drops relations the project no longer builds across the whole target.', risk: 'changes_data' },
	'trigger.toggle': { label: 'Pause and resume schedules and sensors', description: 'Stop or restart automatic runs.', risk: 'operate' },
	'sensor.reset_cursor': { label: 'Reset where a sensor is up to', description: 'Move a sensor’s position so it looks at events again.', risk: 'operate' },
	'run.adhoc': { label: 'Run ad-hoc commands', description: 'Run sqb build and other commands on any selection of nodes outside a declared job, writing to the warehouse.', risk: 'changes_data' },
	'connection.test': { label: 'Test warehouse connections', description: 'Run the connection check from a location.', risk: 'operate' },
	'location.republish': { label: 'Republish locations', description: 'Ask a location to compile and publish again, which runs its discover functions.', risk: 'operate' },
	'snapshot.publish': { label: 'Publish uploaded checkouts', description: 'Replace the default snapshot with code from an uploaded checkout after it compiles.', risk: 'changes_data' },
	'data.preview': { label: 'Preview model rows', description: 'Run a model’s query read-only and see its first rows, which uses warehouse time.', risk: 'operate' },
	'plan.preview': { label: 'Preview build plans', description: 'See what a run would build without running it.', risk: 'read' },
	'location.manage': { label: 'Manage locations and their tokens', description: 'Register locations and create, rotate or revoke their tokens.', risk: 'administer' },
	'user.manage': { label: 'Manage people', description: 'Disable or enable people.', risk: 'administer' },
	'role.assign': { label: 'Give roles', description: 'Assign and remove roles.', risk: 'administer' },
	'audit.view': { label: 'See the audit log', description: 'Read who did what, including denied requests.', risk: 'administer' }
};

export const RISK_LABEL: Record<PermissionRisk, string> = {
	read: 'read',
	operate: 'operate',
	changes_data: 'changes data',
	administer: 'administer'
};

export const RISK_ORDER: readonly PermissionRisk[] = ['read', 'operate', 'changes_data', 'administer'];

export const RISK_TONE: Record<PermissionRisk, string> = {
	read: 'var(--sb-text-faint)',
	operate: 'var(--sb-running)',
	changes_data: 'var(--sb-warning)',
	administer: 'var(--sb-error)'
};

/** Actions that change warehouse data or administer access. */
export function isRisky(action: Capability): boolean {
	const risk = PERMISSIONS[action].risk;
	return risk === 'changes_data' || risk === 'administer';
}

export function permissionLabel(action: Capability): string {
	return PERMISSIONS[action].label;
}

/** Every action, grouped by risk from least to most. */
export const PERMISSIONS_BY_RISK: { risk: PermissionRisk; actions: Capability[] }[] = RISK_ORDER.map((risk) => ({
	risk,
	actions: CAPABILITIES.filter((c) => PERMISSIONS[c].risk === risk)
}));

/** e.g. `Requires "Give roles" (role.assign)`. */
export function requiresText(action: Capability): string {
	return `Requires “${PERMISSIONS[action].label}” (${action})`;
}

const AUDIT_ONLY: Record<string, string> = {
	'session.login': 'Signed in',
	'admin.granted': 'Changed administrators',
	'admin.initialized': 'Set up the first administrator',
	'authorization.denied': 'Denied',
	'cli.login.started': 'Started CLI sign-in',
	'cli.login.decided': 'Decided CLI sign-in',
	'cli.login.exchanged': 'Completed CLI sign-in',
	'error.read': 'Read a node’s error',
	'evidence.read': 'Read sample rows',
	'job.run_requested': 'Requested a job run',
	'location.created': 'Created location',
	'location.work_requested': 'Asked a location to work',
	'location.release_refused': 'Refused location: other SQLBuild version',
	'oidc.flow.created': 'Started SSO sign-in',
	'oidc.flow.consumed': 'Finished SSO sign-in',
	'oidc.authenticated': 'Signed in with SSO',
	'output.read': 'Read run output',
	'password.changed': 'Changed password',
	'principal.created': 'Added person',
	'principal.disabled': 'Disabled person',
	'principal.enabled': 'Enabled person',
	'service_account.created': 'Added service account',
	'service_account.key_rotated': 'Rotated service account key',
	'service_account.key_revoked': 'Stopped service account key',
	'service_account.disabled': 'Disabled service account',
	'service_account.enabled': 'Enabled service account',
	'service_account.role_changed': 'Changed service account role',
	'snapshot.republished': 'Republished',
	'role.assigned': 'Changed role',
	'role.revoked': 'Removed role',
	'run.acknowledged': 'Acknowledged run',
	'run.acknowledgement_withdrawn': 'Withdrew acknowledgement',
	'run.adhoc_requested': 'Requested an ad-hoc run',
	'run.cancel_requested': 'Requested cancel',
	'run.force_cancel_requested': 'Forced cancel',
	'run.rerun_requested': 'Requested rerun',
	'session.created': 'Signed in',
	'session.revoked': 'Signed out',
	'sql.read': 'Read SQL',
	'token.issued': 'Issued token',
	'token.revoked': 'Revoked token',
	'token.rotated': 'Rotated token',
	'trigger.changed': 'Changed trigger'
};

/** Plain name of an audited action, including the audit-only ones. */
export function auditActionLabel(action: string): string {
	return action in PERMISSIONS ? PERMISSIONS[action as Capability].label : (AUDIT_ONLY[action] ?? action);
}
