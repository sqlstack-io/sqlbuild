import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';

export default defineConfig({
	plugins: [svelte({ configFile: false })],
	ssr: { noExternal: true },
	test: {
		// DagNet's no-raw-graph scans DagNet's UI workspace (packages/ and app/src), which an installed
		// package doesn't carry. SQLBuild's own src/lib/components/graph/no-raw-graph.test.ts runs the
		// same check over SQLBuild's pages and the installed ui-kit and dagnet-ui sources.
		exclude: ['**/no-raw-graph.test.ts'],
		include: ['node_modules/@sqlstack/{ui-kit,dagnet-ui}/**/*.test.ts']
	}
});
