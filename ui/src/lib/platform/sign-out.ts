import { signOutFor as signOutOver, type SignOut } from '@sqlstack/dagnet-ui/shell/session';
import type { Bootstrap } from '$lib/api/types';

export type { SignOut };

/**
 * A trusted proxy owns its sign-in, so only its sign-out URL can end it; without one there is no
 * sign-out. Local development has no sign-in.
 */
export const signOutFor = (bootstrap: Pick<Bootstrap, 'authMode' | 'logoutUrl'> | null): SignOut =>
	signOutOver(bootstrap && { login_mode: bootstrap.authMode, logout_url: bootstrap.logoutUrl ?? null });
