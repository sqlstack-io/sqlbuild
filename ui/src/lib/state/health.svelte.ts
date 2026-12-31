import { HealthState } from '@sqlstack/dagnet-ui/health.svelte';
import { isUnsupported } from '$lib/api/client';
import { pageVisibility } from './visibility';

/** Server health, read as DagNet reads it, except that a hidden tab waits and reads it once when shown again. */
class ShownHealth extends HealthState {
	#waiting = false;

	override async refresh(): Promise<void> {
		if (!pageVisibility.hidden()) return super.refresh();
		if (this.#waiting) return;
		this.#waiting = true;
		const off = pageVisibility.onShown(() => {
			off();
			this.#waiting = false;
			void this.refresh();
		});
	}
}

export const health = new ShownHealth(isUnsupported, 'SQLBuild');
