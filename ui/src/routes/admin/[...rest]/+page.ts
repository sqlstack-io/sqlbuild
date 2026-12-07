import { redirect } from '@sveltejs/kit';
import { to } from '$lib/paths';
import type { PageLoad } from './$types';

// People, Roles, Audit log and Check access moved under Settings; their old addresses still open them.
export const load: PageLoad = ({ params, url }) => {
	redirect(308, to(`/settings${params.rest ? `/${params.rest}` : ''}${url.search}`));
};
