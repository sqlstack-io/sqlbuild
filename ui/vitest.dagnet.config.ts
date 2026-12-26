import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';

export default defineConfig({
	plugins: [svelte({ configFile: false })],
	ssr: { noExternal: true },
	test: {
		// no-raw-graph scans DagNet's own UI workspace, which an installed package doesn't carry.
		exclude: ['**/no-raw-graph.test.ts'],
		include: ['node_modules/@sqlstack/{ui-kit,dagnet-ui}/**/*.test.ts']
	}
});
