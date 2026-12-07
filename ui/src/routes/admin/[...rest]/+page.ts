import { redirect } from '@sveltejs/kit';
import { appPath, to } from '$lib/paths';
import type { PageLoad } from './$types';

// People, Roles, Audit log and Check access moved under Settings; their old addresses still open them.
// The path is taken as it was written, so an encoded name such as `a%23b` stays one name.
export const load: PageLoad = ({ url }) => {
	redirect(308, to(`/settings${appPath(url.pathname).slice('/admin'.length)}${url.search}`));
};
