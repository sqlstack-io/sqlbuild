// The People pages' host: who is looking and what they may do, the locations roles are scoped to, and the admin
// routes through the app's client.
import { goto } from '$app/navigation';
import { page } from '$app/state';
import type { PeopleClient } from '@sqlstack/dagnet-ui/people-page/client';
import { usePeopleHost } from '@sqlstack/dagnet-ui/people-page/host';
import { openRow, to } from '$lib/paths';
import { auditActionLabel } from '$lib/platform/permission-catalog';
import { app } from '$lib/state/app.svelte';
import { createResource } from '$lib/state/resource.svelte';

const SERVICE_ACCOUNT_DOCS = 'https://sqlbuild.com/docs/concepts/orchestration/server-access/#service-accounts';

/** Shows the People pages through the app's client; call it as a People route's component starts. */
export function usePeople() {
	const client: PeopleClient = app.client;
	usePeopleHost({
		can: (capability) => app.can(capability),
		get now() {
			return app.now;
		},
		get user() {
			return app.user;
		},
		get locations() {
			return (app.bootstrap?.locations ?? []).map((l) => ({ id: l.id, name: l.name }));
		},
		get passwordSignIn() {
			return app.bootstrap?.authMode === 'password';
		},
		client,
		// Every read here is wrapped the same way, so each is remembered by the read it wraps.
		resource: (load) => createResource(() => load(client), [], { read: String(load) }),
		get url() {
			return page.url;
		},
		replaceUrl: (url) => void goto(url, { replaceState: true, noScroll: true, keepFocus: true }),
		to,
		openRow,
		auditActionLabel,
		product: 'SQLBuild',
		cli: 'sqb',
		serviceAccountDocs: SERVICE_ACCOUNT_DOCS
	});
}
