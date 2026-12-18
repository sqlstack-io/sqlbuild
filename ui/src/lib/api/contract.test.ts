import { readdirSync, readFileSync } from 'node:fs';
import ts from 'typescript';
import { describe, expect, it } from 'vitest';
import { createHttpClient } from './http-client';
import { MockApiClient } from './mock/mock-client';

// The mock stands in for a real server in the demo and the tests, so it shows only what a server can send.

const methodsOf = (client: object) => {
	const names = new Set(Object.keys(client));
	for (let p = Object.getPrototypeOf(client); p && p !== Object.prototype; p = Object.getPrototypeOf(p)) for (const name of Object.getOwnPropertyNames(p)) if (name !== 'constructor') names.add(name);
	return names;
};

/** UI fields the server doesn't send yet, which a mapper fills with one fixed value until it does, and flags whose fixed value is the point. */
const FIXED = [
	// Request flags and result shapes.
	'cancelled', 'full', 'ignore_audit_failures', 'keepalive', 'tail',
	// Kept until the server reports them.
	'builds', 'compiledOnly', 'connectionSummary', 'cost', 'declaration', 'errorDetail', 'exitCode', 'expressions', 'failedDeploy', 'formerKey', 'nodeConditions', 'rootFailures', 'rowsDelta', 'sigkillAt', 'sigtermAt', 'sourceFreshness', 'terminatedAt', 'tickScheduledFor'
];

const isFixed = (e: ts.Expression) =>
	(ts.isStringLiteral(e) && e.text === '') || e.kind === ts.SyntaxKind.NullKeyword || e.kind === ts.SyntaxKind.TrueKeyword || e.kind === ts.SyntaxKind.FalseKeyword || (ts.isArrayLiteralExpression(e) && !e.elements.length) || (ts.isObjectLiteralExpression(e) && !e.properties.length);

/**
 * Property names every HTTP mapper sets only to one fixed literal, never from what the server sent. A coarse check:
 * names are pooled across mappers, so a placeholder whose name is mapped from the server elsewhere goes unseen.
 */
function fixedFields(): string[] {
	const dir = new URL('.', import.meta.url);
	const values = new Map<string, Set<string>>();
	for (const file of readdirSync(dir).filter((f) => f.startsWith('http-') && f.endsWith('.ts') && !f.endsWith('.test.ts'))) {
		const source = ts.createSourceFile(file, readFileSync(new URL(file, dir), 'utf8'), ts.ScriptTarget.Latest, true);
		const visit = (node: ts.Node) => {
			if (ts.isPropertyAssignment(node) || ts.isShorthandPropertyAssignment(node)) {
				const value = ts.isPropertyAssignment(node) && isFixed(node.initializer) ? node.initializer.getText(source) : '*';
				const name = node.name.getText(source);
				values.set(name, (values.get(name) ?? new Set()).add(value));
			}
			ts.forEachChild(node, visit);
		};
		visit(source);
	}
	return [...values].filter(([, vs]) => vs.size === 1 && !vs.has('*')).map(([name]) => name).sort();
}

describe('the mock and the HTTP client', () => {
	it('offer the same reads and actions, apart from the mock helpers and the optional output count', () => {
		const http = methodsOf(createHttpClient({ baseUrl: 'http://ui.test', onUnauthorized: () => {} }));
		const mock = methodsOf(new MockApiClient());
		expect([...mock].filter((name) => !http.has(name) && !name.startsWith('mock'))).toEqual([]);
		expect([...http].filter((name) => !mock.has(name))).toEqual(['countNodeOutputMatches']);
	});

	it('fill no UI field with a fixed placeholder beyond the known ones', () => {
		expect(fixedFields()).toEqual([...FIXED].sort());
	});
});
