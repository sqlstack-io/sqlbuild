<script lang="ts">
	// PROTOTYPE: a snapshot's name as a small tag; the one a Resume moved work to reads stronger.
	let { name, fresh = false, title }: { name: string; fresh?: boolean; title?: string } = $props();
</script>

<span class="snap-tag" class:fresh {title}>{name}</span>

<style>
	.snap-tag {
		display: inline-flex;
		flex: none;
		align-items: center;
		padding: 0 5px;
		border-radius: 4px;
		box-shadow: inset 0 0 0 1px var(--border);
		color: var(--muted-foreground);
		font-family: var(--font-mono);
		font-size: 11px;
		font-weight: 400;
		line-height: 16px;
		white-space: nowrap;
	}
	.fresh {
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--foreground) 55%, transparent);
		color: var(--foreground);
	}
</style>
