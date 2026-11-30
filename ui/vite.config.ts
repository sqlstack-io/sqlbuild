import tailwindcss from '@tailwindcss/vite';
import { sveltekit } from '@sveltejs/kit/vite';
import { loadEnv } from 'vite';
import { defineConfig } from 'vitest/config';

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
