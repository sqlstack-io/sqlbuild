import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';

export default defineConfig({
	plugins: [svelte({ configFile: false })],
	test: { include: ['packages/dagnet-ui/src/login.test.ts', 'packages/dagnet-ui/src/people.test.ts', 'packages/dagnet-ui/smoke.test.ts'] }
});
