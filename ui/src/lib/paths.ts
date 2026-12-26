import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { appPaths } from '@sqlstack/dagnet-ui/shell/paths';

/** The path the UI is served under: empty when `sqb server` serves it, `/demo` for the static demo. */
export const { to, appPath, openRow } = appPaths(resolve('/').replace(/\/$/, ''), goto);
