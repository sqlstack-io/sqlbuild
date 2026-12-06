import { MediaQuery } from 'svelte/reactivity';

const wide = new MediaQuery('min-width: 48rem');

/**
 * The navigation drawer: below 48rem (Tailwind's `md`) the sidebar is a drawer opened from the page header, and
 * the header itself is compact. Nothing of either is drawn at desktop width.
 */
class NavDrawer {
	open = $state(false);
	get narrow() {
		return !wide.current;
	}
}

export const navDrawer = new NavDrawer();
