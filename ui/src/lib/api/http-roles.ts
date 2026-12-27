import { roleDetailOf as roleDetailOfWith, toRoleDefinition as toRoleDefinitionWith } from '@sqlstack/dagnet-ui/roles';
import type { components } from '$control/schema.d.ts';
import type { BuiltInRole } from './types';
import type { RoleAssignment, RoleDefinition, RoleDetail } from './types/platform';

type Wire = components['schemas'];

/** What each built-in role is for; the server owns their actions. */
export const BUILT_IN_DESCRIPTION: Record<BuiltInRole, string> = {
	viewer: 'Sees runs, jobs, triggers, checks and the catalog.',
	operator: 'Runs jobs, cancels and reruns runs, and pauses or resumes triggers.',
	developer: 'Everything an operator does, plus SQL, ad-hoc runs and connection tests.',
	admin: 'Every action, including people, roles and the audit log.'
};

const describe = (role: BuiltInRole) => BUILT_IN_DESCRIPTION[role];

/** A role as the Roles list shows it. */
export const toRoleDefinition = (wire: Wire['RoleOverview']): RoleDefinition => toRoleDefinitionWith(wire, describe) as RoleDefinition;

/** One role with what each selector matched at the latest publish and who holds it here. */
export const roleDetailOf = (wire: Wire['RoleOverview'], assignments: RoleAssignment[], locationKey: string): RoleDetail =>
	roleDetailOfWith(wire, assignments, locationKey, describe) as RoleDetail;
