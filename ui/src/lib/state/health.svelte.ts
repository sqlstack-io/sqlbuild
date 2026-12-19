import { HealthState } from '@sqlstack/dagnet-ui/health.svelte';
import { isUnsupported } from '$lib/api/client';

export const health = new HealthState(isUnsupported, 'SQLBuild');
