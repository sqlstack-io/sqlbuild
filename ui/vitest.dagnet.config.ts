import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';

export default defineConfig({
	plugins: [svelte({ configFile: false })],
	ssr: { noExternal: true },
	test: { exclude: [], include: ['node_modules/@sqlstack/{ui-kit,dagnet-ui}/**/*.test.ts'] }
});
