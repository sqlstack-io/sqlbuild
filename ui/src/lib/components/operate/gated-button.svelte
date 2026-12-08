<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { Capability } from '$lib/api';
	import Button, { type ButtonSize, type ButtonVariant } from '$lib/components/ui/button/button.svelte';
	import { app } from '$lib/state/app.svelte';

	// An action button that is disabled, with a "Requires …" hint, unless the
	// principal holds every capability in `requires`. The server still checks.
	let {
		requires,
		variant = 'outline',
		size = 'bar',
		disabled = false,
		reason,
		busy = false,
		hint,
		label,
		onclick,
		children
	}: {
		requires: Capability | Capability[];
		variant?: ButtonVariant;
		size?: ButtonSize;
		/** Disabled for a reason other than permissions. */
		disabled?: boolean;
		reason?: string;
		busy?: boolean;
		/** The tooltip while the button can be used. */
		hint?: string;
		/** The accessible name, when it says more than the visible text. */
		label?: string;
		onclick?: () => void;
		children: Snippet;
	} = $props();

	const needed = $derived((Array.isArray(requires) ? requires : [requires]).filter((c) => !app.can(c)));
	const title = $derived(needed.length ? app.refusal(`You don't have permission to do this (${needed.join(', ')})`) : disabled ? reason : hint);
</script>

<span class="gated" {title}>
	<Button {variant} {size} disabled={needed.length > 0 || disabled || busy} {onclick} aria-busy={busy} aria-label={needed.length ? undefined : label}>
		{@render children()}
	</Button>
</span>

<style>
	.gated {
		display: inline-flex;
	}
</style>
