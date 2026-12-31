<script lang="ts">
	import type { LostRunBlock, LostRunBlocks } from '$lib/api';
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { formatClock } from '@sqlstack/ui-kit/time';
	import { shortRunId } from '$lib/operate/labels';
	import { to } from '$lib/paths';
	import { app } from '$lib/state/app.svelte';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import ConfirmStoppedDialog from '$lib/components/platform/confirm-stopped-dialog.svelte';

	// Nodes a lost run blocks because its warehouse statements may still write them: on the lost run's page, the
	// nodes it still holds; on a run that failed for them, which lost run blocks them. Each clears by itself at
	// its time, or sooner when someone with run.cancel confirms the lost run's statements stopped. With `node`,
	// in a node's drawer: only the lost run blocking that node.
	let { runId, status, node = null }: { runId: string; status: string; node?: string | null } = $props();

	let blocks = $state<LostRunBlocks | null>(null);
	let confirming = $state<LostRunBlock | null>(null);
	const readable = $derived(app.client.supports('readLostRunBlocks'));
	const mayConfirm = $derived(app.client.supports('confirmStopped') && app.can('run.cancel'));

	async function read() {
		if (!app.scope) return;
		blocks = await app.client.readLostRunBlocks(app.scope, runId).catch(() => null);
	}

	$effect(() => {
		// A run blocks or is blocked only once it has ended; read again when its status changes.
		if (readable && (status === 'failed' || status === 'cancelled')) void read();
		else blocks = null;
	});

	const nodes = (keys: string[]) => (keys.length > 3 ? `${keys.slice(0, 3).join(', ')} and ${keys.length - 3} more` : keys.join(', '));
</script>

{#if blocks?.blocking && !node}
	{@const b = blocks.blocking}
	<div class="banner" role="status" data-testid="lost-run-blocking">
		<span class="icon"><TriangleAlertIcon size={15} /></span>
		<div class="text">
			<strong>This run's process was lost before it stopped its warehouse statements.</strong>
			It still holds {b.nodeKeys.length === 1 ? '1 node' : `${b.nodeKeys.length} nodes`} ({nodes(b.nodeKeys)}) until {formatClock(b.clearsAt, app.now)}; other runs can't write {b.nodeKeys.length === 1 ? 'it' : 'them'} before then.
		</div>
		{#if mayConfirm}<Button size="sm" variant="outline" onclick={() => (confirming = b)} data-testid="lost-run-confirm">Confirm stopped</Button>{/if}
	</div>
{/if}
{#each (blocks?.blockedBy ?? []).filter((b) => !node || b.nodeKeys.includes(node)) as b (b.runId)}
	<div class="banner" class:compact={!!node} role="status" data-testid="lost-run-blocked-by">
		<span class="icon"><TriangleAlertIcon size={15} /></span>
		<div class="text">
			<strong>{node ?? nodes(b.nodeKeys)} blocked:</strong>
			<a href={to(`/runs/${b.runId}`)}>run {shortRunId(b.runId)}</a> was lost and its warehouse statements couldn't be confirmed stopped. Clears automatically at {formatClock(b.clearsAt, app.now)}.
		</div>
		{#if mayConfirm}<Button size="sm" variant="outline" onclick={() => (confirming = b)} data-testid="lost-run-confirm">Confirm stopped</Button>{/if}
	</div>
{/each}
{#if confirming && app.scope}
	<ConfirmStoppedDialog scope={app.scope} block={confirming} open onconfirmed={read} onclose={() => (confirming = null)} />
{/if}

<style>
	.banner {
		--tone: var(--sb-warning);
		display: flex;
		flex-wrap: wrap;
		align-items: flex-start;
		gap: 10px;
		padding: 9px 24px;
		border-bottom: 1px solid color-mix(in srgb, var(--tone) 30%, var(--border));
		background: color-mix(in srgb, var(--tone) 7%, var(--background));
		font-size: 13px;
	}
	.banner.compact {
		padding: 8px 10px;
		border: 1px solid color-mix(in srgb, var(--tone) 30%, var(--border));
		border-radius: var(--radius);
		font-size: 12.5px;
	}
	.icon {
		display: grid;
		height: 20px;
		place-items: center;
		color: var(--tone);
	}
	.text {
		min-width: 12rem;
		flex: 1;
		line-height: 20px;
	}
	strong {
		margin-right: 6px;
		font-weight: 600;
	}
	a {
		color: var(--primary);
	}
	a:hover {
		text-decoration: underline;
	}
</style>
