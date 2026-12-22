<script lang="ts">
	import TagIcon from '@lucide/svelte/icons/tag';
	import FolderIcon from '@lucide/svelte/icons/folder';
	import BriefcaseIcon from '@lucide/svelte/icons/briefcase';
	import FolderKanbanIcon from '@lucide/svelte/icons/folder-kanban';
	import ShapesIcon from '@lucide/svelte/icons/shapes';
	import BoxIcon from '@lucide/svelte/icons/box';
	import HistoryIcon from '@lucide/svelte/icons/history';
	import CirclePlayIcon from '@lucide/svelte/icons/circle-play';
	import CircleXIcon from '@lucide/svelte/icons/circle-x';
	import SkipForwardIcon from '@lucide/svelte/icons/skip-forward';
	import type { Component } from 'svelte';
	import type { SelectorIcons } from './selector-suggest';

	// The icon of a selector type; a bare name is a node, or a folder when it holds `/`. `icons` are the app's own
	// selector types'.
	let { type, folder = false, recent = false, icons = {} }: { type: string | null; folder?: boolean; recent?: boolean; icons?: SelectorIcons } = $props();

	const ICONS: Record<string, Component<{ size?: number }>> = { tag: TagIcon, path: FolderIcon, job: BriefcaseIcon, jobpath: FolderKanbanIcon, kind: ShapesIcon, run: CirclePlayIcon, failed: CircleXIcon, skipped: SkipForwardIcon };
	const Icon = $derived(recent ? HistoryIcon : type ? (ICONS[type] ?? icons[type] ?? BoxIcon) : folder ? FolderIcon : BoxIcon);
</script>

<span class="selector-icon"><Icon size={13} /></span>

<style>
	.selector-icon {
		display: inline-flex;
		flex: none;
		color: var(--sb-text-faint);
	}
</style>
