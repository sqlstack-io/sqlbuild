<script lang="ts">
	import SegmentedFilter from '@sqlstack/ui-kit/list/segmented-filter.svelte';
	import CodePreview from '@sqlstack/dagnet-ui/code-preview.svelte';
	import { compileRefs, highlightLines } from '$lib/sql/outline';

	// dagnet-ui's code preview with SQLBuild's SQL: highlighted lines and the Raw and Compiled switch.
	let {
		file,
		code,
		language = 'sql',
		maxLines = 12,
		compiled,
		mode = $bindable<'raw' | 'compiled'>('raw'),
		scroll = false,
		onOpen
	}: {
		file: string;
		code: string;
		language?: 'sql' | 'text';
		maxLines?: number;
		/** Compiled SQL from the server; defaults to substituting refs in `code`. */
		compiled?: string;
		mode?: 'raw' | 'compiled';
		/** Grows with the code, then scrolls; long lines scroll sideways instead of wrapping. */
		scroll?: boolean;
		onOpen?: () => void;
	} = $props();

	const sql = $derived(language === 'sql');
	const shown = $derived(sql && mode === 'compiled' ? (compiled ?? compileRefs(code)) : code);
</script>

{#snippet sqlMode()}
	<SegmentedFilter label="SQL" bind:value={mode} options={[{ value: 'raw', label: 'Raw' }, { value: 'compiled', label: 'Compiled' }]} />
{/snippet}

<CodePreview {file} code={shown} {maxLines} {scroll} {onOpen} highlight={sql ? (text) => highlightLines(text, false) : undefined} toggle={sql ? sqlMode : undefined} />
