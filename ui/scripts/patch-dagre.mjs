// Runs after `npm ci`. dagre 3.0.0 walks the layout graph recursively in two places, one call deeper for each
// node along a path: ordering's first pass (`initOrder`) and cycle removal (`dfsFAS`). A box holding a chain of
// about 600 cards overflows the browser's stack. This rewrites both walks as loops that visit nodes, and check
// edges, in exactly the order the recursion does, so every layout is unchanged. dagre exports neither walk, and
// its `customOrder` hook can only call its own `order`, so the bundle itself is patched. Each replacement must
// match exactly once, so a different dagre fails the install here instead of shipping the overflow again.
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const VERSION = '3.0.0';
const dir = join(dirname(fileURLToPath(import.meta.url)), '..', 'node_modules', '@dagrejs', 'dagre');
const pkg = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'));
if (pkg.version !== VERSION) {
	throw new Error(`scripts/patch-dagre.mjs patches @dagrejs/dagre ${VERSION}, but ${pkg.version} is installed. Check whether its initOrder and dfsFAS still recurse, then update or remove the patch.`);
}

const PATCHES = [
	[
		// initOrder: a preorder walk from each node in rank order, each successor in turn.
		'function s(d){if(n[d])return;n[d]=!0;let l=e.node(d);i[l.rank].push(d);let u=e.successors(d);u&&u.forEach(s)}',
		'function s(d){let q=[d];for(;q.length;){let v=q.pop();if(n[v])continue;n[v]=!0;i[e.node(v).rank].push(v);let u=e.successors(v);if(u)for(let x=u.length-1;x>=0;x--)q.push(u[x])}}'
	],
	[
		// dfsFAS: an edge back to a node still on the walk's path is one to reverse; each node's out-edges in turn.
		'function o(i){Object.hasOwn(r,i)||(r[i]=!0,t[i]=!0,e.outEdges(i).forEach(s=>{Object.hasOwn(t,s.w)?n.push(s):o(s.w)}),delete t[i])}',
		'function o(i){if(Object.hasOwn(r,i))return;r[i]=!0;t[i]=!0;let f=[[i,e.outEdges(i),0]];for(;f.length;){let a=f[f.length-1];if(a[2]<a[1].length){let s=a[1][a[2]++];if(Object.hasOwn(t,s.w))n.push(s);else if(!Object.hasOwn(r,s.w)){r[s.w]=!0;t[s.w]=!0;f.push([s.w,e.outEdges(s.w),0])}}else{delete t[a[0]];f.pop()}}}'
	]
];

// The bundle Vite and Vitest import.
const file = join(dir, pkg.exports['.'].import);
let text = readFileSync(file, 'utf8');
for (const [from, to] of PATCHES) {
	if (text.includes(to)) continue;
	const found = text.split(from).length - 1;
	if (found !== 1) throw new Error(`scripts/patch-dagre.mjs: expected one recursive walk in ${file}, found ${found}`);
	text = text.replace(from, to);
}
writeFileSync(file, text);
