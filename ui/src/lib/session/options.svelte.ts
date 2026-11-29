// Run-page options to try in a design session. Each is off by default, which is today's behaviour, and is
// remembered per browser. `?try=tree-column,zoom-to-job` turns the named ones on for that page load, as
// does `?try=none` for none, so a link shows one combination without changing what the browser remembers.
import { browser } from '$app/environment';

export const SESSION_OPTIONS = [
	{ key: 'tree-column', label: 'Tree column', title: 'The tree as a full-height column beside the view and the log, in place of the 40/60 split' },
	{ key: 'zoom-to-job', label: 'Zoom to job', title: 'Opening a job zooms the timeline to its start and end' },
	{ key: 'job-count-filters', label: 'Job count filters', title: 'The job counts in the header filter the tree to the jobs in that state' }
] as const;
export type SessionOption = (typeof SESSION_OPTIONS)[number]['key'];

const STORAGE = (key: SessionOption) => `sqlbuild.session.${key}`;
const tried = browser ? new URLSearchParams(location.search).get('try') : null;
const on = $state(
	Object.fromEntries(
		SESSION_OPTIONS.map(({ key }) => [key, tried !== null ? tried.split(',').includes(key) : browser && localStorage.getItem(STORAGE(key)) === '1'])
	) as Record<SessionOption, boolean>
);

export const sessionOptions = {
	on: (key: SessionOption): boolean => on[key],
	toggle(key: SessionOption) {
		on[key] = !on[key];
		localStorage.setItem(STORAGE(key), on[key] ? '1' : '0');
	}
};
