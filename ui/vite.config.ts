import tailwindcss from '@tailwindcss/vite';
import { sveltekit } from '@sveltejs/kit/vite';
import { loadEnv } from 'vite';
import { defineConfig } from 'vitest/config';

// The modules of bits-ui's shared layers, and the libraries they use, that every page loads through the layout's menus.
const BITS_CORE = new RegExp(
	'/node_modules/(' +
		[
			'bits-ui/dist/bits/utilities/(floating-layer|popper-layer|focus-scope|portal|config|dismissible-layer|escape-layer|text-selection-layer|is-using-keyboard|scroll-lock)/',
			'bits-ui/dist/bits/menu/(utils|menu\\.svelte)\\.js',
			'bits-ui/dist/internal/floating-svelte/',
			'bits-ui/dist/internal/(attrs|kbd-constants|locale|get-directional-keys|is|roving-focus-group|animations-complete|presence-manager\\.svelte|noop|create-id|events|debounce|elements|dom|focus|tabbable|arrays|box-auto-reset\\.svelte|dom-typeahead\\.svelte|use-id|shared-state\\.svelte|body-scroll-lock\\.svelte)\\.js',
			'@floating-ui/',
			'svelte-toolbelt/',
			'runed/',
			'tabbable/',
			'style-to-object/',
			'inline-style-parser/'
		].join('|') +
		')'
);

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
		// The selector parser's WebAssembly, which `$lib/selection/selector-syntax.ts` inlines with `?inline`.
		assetsInclude: ['**/*.wasm'],
		// Kept in one file, a page that uses only some of the shared layers, such as a modal, doesn't split them into
		// another file every page then loads. Only these modules: a wider match pulls what they reach onto every page.
		build: {
			rollupOptions: {
				output: {
					manualChunks(id: string) {
						if (BITS_CORE.test(id)) return 'bits-ui';
						// Graph and list controls share these arrows. Load them together instead of preloading each direction.
						if (id.includes('/@lucide/svelte/dist/icons/chevron')) return 'chevrons';
					}
				}
			}
		},
		test: { include: ['src/**/*.test.ts', 'packages/*/src/**/*.test.ts'], environment: 'node' },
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
