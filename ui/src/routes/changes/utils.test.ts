import { describe, expect, it } from 'vitest';
import type { NodeChange } from '$lib/api';
import { nodeHref } from './utils';
import { shortRevision } from '@sqlstack/dagnet-ui/changes';

describe('shortRevision', () => {
	it('shortens a full commit hash to 7 characters', () => {
		expect(shortRevision('7d2e41a9c0b3f18e2d4a6b7c9e0f1a2b3c4d5e6f')).toBe('7d2e41a');
	});

	it('keeps a short hash, a tag or a branch name as it is', () => {
		expect(shortRevision('7d2e41a')).toBe('7d2e41a');
		expect(shortRevision('v1.4.0')).toBe('v1.4.0');
		expect(shortRevision('orders-release')).toBe('orders-release');
	});
});

const change = (key: string, over: Partial<NodeChange> = {}): NodeChange => ({ key, kind: null, op: 'changed', formerKey: null, compiledOnly: false, detail: '', columns: [], ...over });

describe('nodeHref', () => {
	it('links a changed model to its catalog page, and an audit, which has none, nowhere', () => {
		expect(nodeHref(change('model:orders'), true)).toBe('/catalog/model:orders?tab=drift');
		expect(nodeHref(change('audit:unique:model:orders:order_id'), true)).toBeNull();
		expect(nodeHref(change('audit:unique:model:orders:order_id'), false)).toBeNull();
	});
});
