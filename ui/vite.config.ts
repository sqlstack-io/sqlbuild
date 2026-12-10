import tailwindcss from '@tailwindcss/vite';
import { sveltekit } from '@sveltejs/kit/vite';
import { loadEnv } from 'vite';
import { defineConfig } from 'vitest/config';

const BITS_CORE = /\/node_modules\/(bits-ui\/dist\/(internal|bits\/utilities|bits\/menu)\/|@floating-ui\/|svelte-toolbelt\/|runed\/|tabbable\/|style-to-object\/|inline-style-parser\/)/;

// `SQB_SERVER_URL` proxies `/api` to a running `sqb server` during development.
// The server only accepts browser sessions from its configured HTTPS origin, so
// `SQB_SERVER_ORIGIN` names that origin and the proxy presents it upstream. `SQB_SERVER_USER` signs every
// request in as that person, as a reverse proxy the server trusts would (`[trusted_proxy.identities]`).
export default defineConfig(({ mode }) => {
	const env = loadEnv(mode, process.cwd(), 'SQB_');
	const target = env.SQB_SERVER_URL;
	const origin = env.SQB_SERVER_ORIGIN;
	const user = env.SQB_SERVER_USER;
	return {
		plugins: [tailwindcss(), sveltekit()],
		// The layout's menus load bits-ui's shared layers on every page. Kept in one file, a page that uses only some
		// of them, such as a dialog, doesn't split them into another file every page then loads.
		build: { rollupOptions: { output: { manualChunks: (id: string) => (BITS_CORE.test(id) ? 'bits-ui' : undefined) } } },
		test: { include: ['src/**/*.test.ts'], environment: 'node' },
		server: target
			? {
					proxy: {
						'/api': {
							target,
							headers: { ...(origin ? { host: new URL(origin).host, origin } : {}), ...(user ? { 'x-sqb-user': user } : {}) }
						}
					}
				}
			: undefined
	};
});
