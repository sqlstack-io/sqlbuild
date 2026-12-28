import { providerFields } from '@sqlstack/dagnet-ui/provider-usage';
import type { components } from '$control/schema.d.ts';
import type { ProviderConnection, ProviderConsumer } from './types';

type Wire = components['schemas'];

export function toProviders(wire: Wire['ProvidersRead']): ProviderConnection[] {
	return wire.providers.map((p) => ({
		...providerFields(p),
		usedBy: p.used_by.map((c) => ({ kind: c.kind as ProviderConsumer['kind'], name: c.name }))
	}));
}
