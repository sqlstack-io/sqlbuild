import type { RoleDefinition } from '$lib/api';
import { app } from '$lib/state/app.svelte';
import { createResource } from '$lib/state/resource.svelte';

/** Roles of the selected location. Must be created during component initialisation. */
export function createRolesState() {
	const can = () => app.can('role.assign');
	const roles = createResource((client, scope) => (can() ? client.listRoles(scope.locationId) : Promise.resolve([] as RoleDefinition[])));

	return {
		roles,
		refresh() {
			roles.refresh();
		}
	};
}

export type RolesState = ReturnType<typeof createRolesState>;
