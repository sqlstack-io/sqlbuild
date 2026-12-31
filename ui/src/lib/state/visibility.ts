import { browser } from '$app/environment';

/** Whether the tab is hidden, and a way to hear it shown again. Outside a browser it never hides. */
export type PageVisibility = { hidden: () => boolean; onShown: (run: () => void) => () => void };

export const pageVisibility: PageVisibility = {
	hidden: () => browser && document.hidden,
	onShown(run) {
		if (!browser) return () => {};
		const shown = () => {
			if (!document.hidden) run();
		};
		document.addEventListener('visibilitychange', shown);
		return () => document.removeEventListener('visibilitychange', shown);
	}
};

/** Runs `run` every `ms` while the tab is shown. Ticks while it is hidden run it once when it is shown again. */
export function visibleInterval(run: () => void, ms: number, page: PageVisibility = pageVisibility): () => void {
	let missed = false;
	const timer = setInterval(() => (page.hidden() ? (missed = true) : run()), ms);
	const off = page.onShown(() => {
		if (!missed) return;
		missed = false;
		run();
	});
	return () => {
		clearInterval(timer);
		off();
	};
}
