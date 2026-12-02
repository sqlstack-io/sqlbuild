import { dev } from '$app/environment';
import { error } from '@sveltejs/kit';
import type { PageLoad } from './$types';

// A layout and rendering harness for very large graphs, for `vite dev` only: a built UI has no such page.
export const load: PageLoad = () => {
	if (!dev) error(404, 'Not found');
};
