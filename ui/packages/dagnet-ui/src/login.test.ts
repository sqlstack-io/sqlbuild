import Login from '@sqlstack/dagnet-ui/login.svelte';
import { render } from 'svelte/server';
import { expect, it } from 'vitest';

it('renders the standalone sign-in page without host branding or routes', () => {
	const { head, body } = render(Login, {
		props: {
			keysOnly: async () => false,
			loginWithPassword: async () => 'rejected' as const,
			onSignedIn: () => {}
		}
	});
	expect(head).toContain('Sign in · Dagnet');
	expect(body).toContain('Dagnet');
	expect(body).not.toContain('<img');
	expect(body).toContain('autocomplete="current-password"');
});
