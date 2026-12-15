// sqb's own selector parser (crates/sqlbuild-selector-syntax), built to WebAssembly by `make ui-selector-wasm` and
// inlined in the bundle, so the UI splits and reads selections exactly as the CLI does. Compiled once, synchronously:
// it is a few tens of kilobytes, well under the size browsers allow on the main thread.

import wasm from './selector-syntax.wasm?inline';

type Exports = {
	memory: WebAssembly.Memory;
	alloc(length: number): number;
	free(pointer: number, length: number): void;
	selection(pointer: number, length: number): bigint;
	kinds(): bigint;
};

/** One comma part of a token, as the parser reads it; offsets are into the whole selection text. */
export type ParsedPart = { start: number; end: number } & (
	| { kind: string; value: string; upstream: boolean; downstream: boolean }
	| { path: [string, string]; upstream: boolean; downstream: boolean }
	| { error: { code: string; message: string } }
);
/** One whitespace-separated token and its comma parts. */
export type ParsedToken = { start: number; end: number; parts: ParsedPart[] };

const exports = (() => {
	// A loop, not `Uint8Array.from` with a mapping function, which would call it once for each of the tens of thousands of bytes.
	const text = atob(wasm.slice(wasm.indexOf(',') + 1));
	const bytes = new Uint8Array(text.length);
	for (let i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i);
	return new WebAssembly.Instance(new WebAssembly.Module(bytes)).exports as unknown as Exports;
})();

function json(packed: bigint): unknown {
	const pointer = Number(packed >> 32n);
	const length = Number(packed & 0xffffffffn);
	const text = new TextDecoder().decode(new Uint8Array(exports.memory.buffer, pointer, length));
	exports.free(pointer, length);
	return JSON.parse(text);
}

/** `text`'s tokens and their parts, as `sqb build -s` reads them. */
export function readSelection(text: string): ParsedToken[] {
	const bytes = new TextEncoder().encode(text);
	const pointer = exports.alloc(bytes.length);
	new Uint8Array(exports.memory.buffer, pointer, bytes.length).set(bytes);
	const tokens = json(exports.selection(pointer, bytes.length)) as ParsedToken[];
	exports.free(pointer, bytes.length);
	return tokens;
}

/** Every kind a selector may name before `:`. */
export const SELECTOR_KINDS = json(exports.kinds()) as readonly string[];
