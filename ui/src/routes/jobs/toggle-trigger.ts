import type { TriggerChanges } from '@sqlstack/dagnet-ui/trigger-changes.svelte';
import type { Trigger } from '@sqlstack/dagnet-ui/triggers';
import { app } from '$lib/state/app.svelte';

export function toggleTrigger(changes: TriggerChanges, trigger: Trigger) {
	const scope = app.scope;
	if (!scope) return;
	const state = trigger.state === 'running' ? 'paused' : 'running';
	void changes.make({ action: 'Turn on', send: (resume) => app.client.setTriggerStates(scope, [trigger.id], state, null, resume), shows: { ids: [trigger.id], state } });
}
