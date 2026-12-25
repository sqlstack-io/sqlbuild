<script lang="ts">
	import Login from '@sqlstack/dagnet-ui/login.svelte';
	import dark from '$website/src/assets/logo-dark.png';
	import light from '$website/src/assets/logo-light.png';
	import { page } from '$app/state';
	import { keysOnly, loginWithPassword } from '$lib/api/http-client';
	import { safeNext } from '@sqlstack/dagnet-ui/shell/next';
	import { to } from '$lib/paths';

	function onSignedIn() {
		window.location.assign(to(safeNext(page.url.searchParams.get('next'))));
	}
</script>

<Login brand={{ name: 'SQLBuild', logos: { light, dark } }} {keysOnly} {loginWithPassword} {onSignedIn} />
