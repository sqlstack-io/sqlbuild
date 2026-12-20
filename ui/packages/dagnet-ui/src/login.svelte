<script lang="ts">
	import Button from '@sqlstack/ui-kit/button/button.svelte';
	import { onMount } from 'svelte';

	let { brand = { name: 'Dagnet' }, keysOnly, loginWithPassword, onSignedIn }: {
		brand?: { name: string; logos?: { light: string; dark: string } };
		keysOnly: () => Promise<boolean>;
		loginWithPassword: (username: string, password: string) => Promise<'ok' | 'rejected' | 'throttled' | 'unavailable'>;
		onSignedIn: () => void;
	} = $props();

	let username = $state('');
	let password = $state('');
	let busy = $state(false);
	let problem = $state<string | null>(null);
	/** A server without sign-in for people says so instead of asking for a password. */
	let onlyKeys = $state(false);
	onMount(() => void keysOnly().then((keys) => (onlyKeys = keys), () => {}));

	const problems = $derived({
		rejected: 'That name and password did not match.',
		throttled: 'Too many attempts. Wait a minute, then try again.',
		unavailable: `Couldn't reach the ${brand.name} server. Try again.`
	});

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		problem = null;
		const outcome = await loginWithPassword(username, password).catch(() => 'unavailable' as const);
		busy = false;
		if (outcome === 'ok') {
			onSignedIn();
			return;
		}
		password = '';
		problem = problems[outcome];
	}
</script>

<svelte:head><title>Sign in · {brand.name}</title></svelte:head>

<div class="grid h-screen place-items-center p-8">
	<form class="flex w-full max-w-xs flex-col gap-3" onsubmit={submit}>
		{#if brand.logos}
			<img src={brand.logos.light} alt={brand.name} class="mb-2 h-7 w-auto self-start dark:hidden" />
			<img src={brand.logos.dark} alt={brand.name} class="mb-2 hidden h-7 w-auto self-start dark:block" />
		{:else}
			<span class="mb-2 text-xl font-semibold">{brand.name}</span>
		{/if}
		<h1 class="text-[15px] font-semibold">Sign in</h1>
		{#if onlyKeys}
			<p class="text-[13px]" data-testid="keys-only">This server has no sign-in for people. Scripts call it with a service account key.</p>
		{:else}
			<label class="flex flex-col gap-1 text-[12.5px]">
				Name
				<input class="rounded-md border border-border bg-transparent px-2.5 py-1.5 text-[13px]" name="username" autocomplete="username" required bind:value={username} />
			</label>
			<label class="flex flex-col gap-1 text-[12.5px]">
				Password
				<input class="rounded-md border border-border bg-transparent px-2.5 py-1.5 text-[13px]" name="password" type="password" autocomplete="current-password" required bind:value={password} />
			</label>
			{#if problem}<p class="text-[12.5px]" style:color="var(--sb-error)" role="alert">{problem}</p>{/if}
			<Button type="submit" variant="default" disabled={busy}>{busy ? 'Signing in…' : 'Sign in'}</Button>
		{/if}
	</form>
</div>
