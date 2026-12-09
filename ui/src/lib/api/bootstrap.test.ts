import { describe, expect, it } from 'vitest';
import { toBootstrap } from './http-client';

type BootstrapCase = {
	description: string;
	proxy: { display_name?: string; logout_url?: string };
	expected: { displayName: string; logoutUrl: string | undefined; serverVersion: string };
};

const cases: BootstrapCase[] = [
	{
		description: 'a proxy-reported display name and sign-out URL are shown, with the server version',
		proxy: { display_name: 'Orders Viewer', logout_url: 'https://sign-in.example.com/logout' },
		expected: { displayName: 'Orders Viewer', logoutUrl: 'https://sign-in.example.com/logout', serverVersion: '0.330.0' }
	},
	{
		description: 'without them the username is shown and there is no sign-out URL',
		proxy: {},
		expected: { displayName: 'orders-viewer', logoutUrl: undefined, serverVersion: '0.330.0' }
	}
];

describe('toBootstrap', () => {
	it.each(cases)('$description', ({ proxy, expected }) => {
		const bootstrap = toBootstrap({
			version: '0.330.0',
			login_mode: 'trusted_proxy',
			access: { name: 'orders-viewer', principal_id: 'p', actions: [], locations: [] },
			preferences: { job_graph_folders: false },
			...proxy
		});

		expect({ displayName: bootstrap.user.displayName, logoutUrl: bootstrap.logoutUrl, serverVersion: bootstrap.serverVersion }).toEqual(expected);
	});
});
