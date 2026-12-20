export type PrincipalKind = 'user' | 'service' | 'scheduler' | 'sensor' | 'system';
export type Principal = {
	kind: PrincipalKind;
	/** Stable handle, e.g. a user name or `scheduler`. */
	name: string;
	displayName: string;
};
