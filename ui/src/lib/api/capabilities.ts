import type { Capability } from './types';

/** The capabilities that open Settings: any one of them shows its group. */
export const ADMIN_CAPABILITIES: readonly Capability[] = ['location.manage', 'user.manage', 'role.assign', 'audit.view'];
