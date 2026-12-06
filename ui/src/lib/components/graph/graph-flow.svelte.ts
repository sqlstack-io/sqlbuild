// What every graph on the canvas does between its data and the screen: draw cards, let Svelte Flow measure
// them, lay them out, then keep the clicked card where it was on screen or fit the view. A component makes
// one `GraphFlow` while it starts, binds `GraphCanvas`'s nodes, edges and view to it, passes it as `flow`,
// and hands it each graph it draws with `show`. The canvas lays the graph out (`follow`), so a layout that
// fails fails inside the canvas, where the graph's error boundary catches it.

import type { Edge, Node } from '@xyflow/svelte';
import { tick, untrack } from 'svelte';
import { absolutePosition, anchoredViewport, viewKeeping, viewShowing, type Viewport } from '$lib/lineage/fit';

/**
 * Whether the layout waits for Svelte Flow to measure a node: cards that size themselves by their content do;
 * a node the graph gives a width and height, such as a box or a member job's card, doesn't. Svelte Flow measures
 * only the cards in view on a large graph, so waiting for one it never draws would never lay the graph out.
 */
const measuredByFlow = (n: Node) => !(n.width && n.height);

export type GraphFlowOptions = {
	layout: (nodes: Node[], edges: Edge[]) => Node[];
	/** Fit the view after every layout, not only the first and those `refit` asks for. */
	fitEachLayout?: boolean;
	/** Lay out again when a card's measured height changes, such as a card showing more fields. */
	followHeights?: boolean;
	/** The page's own view after a layout of a shown graph, such as centring on a node a search found; true when it placed the view, so it isn't fitted. */
	place?: () => boolean;
};

export class GraphFlow {
	nodes = $state.raw<Node[]>([]);
	edges = $state.raw<Edge[]>([]);
	fit = $state<((opts?: { duration?: number }) => void) | undefined>();
	fitted = $state(false);
	viewport = $state<Viewport>({ x: 0, y: 0, zoom: 1 });
	setViewport = $state<((v: Viewport) => void) | undefined>();
	/** The canvas's size on screen, set by the canvas. */
	pane: (() => { width: number; height: number }) | undefined;

	/** What is drawn, by `show`, and what was last laid out: its shape, and with `followHeights` its cards' heights. */
	#shape = '';
	#laidOutShape = '';
	#laidOut = '';
	#refit = false;
	/** Asks the canvas to lay out what is drawn again, as a Reset does. */
	#again = $state(0);
	#anchor: { id: string; before: { x: number; y: number }; view: Viewport } | null = null;
	#options: GraphFlowOptions;

	constructor(options: GraphFlowOptions) {
		this.#options = options;
	}

	/** Lays out what is drawn once its cards are measured; the canvas runs it in an effect of its own. */
	follow() {
		const nodes = this.nodes;
		void this.#again;
		if (!nodes.length) return;
		const cards = nodes.filter(measuredByFlow);
		if (!cards.every((n) => n.measured?.width && n.measured?.height)) return;
		const key = this.#options.followHeights ? `${this.#shape}|${cards.map((n) => Math.round(n.measured!.height!)).join(',')}` : this.#shape;
		if (key === this.#laidOut) return;
		this.#laidOut = key;
		this.#laidOutShape = this.#shape;
		untrack(() => this.#layOut());
	}

	/** The cards are on the page but not yet laid out. */
	get pending(): boolean {
		return this.#laidOutShape !== this.#shape;
	}

	/**
	 * Draws `graph`. The same cards in the same boxes as before (`shape`) keep their places, and only the
	 * cards whose data changed are replaced (`refresh`, by default their data), so a live update redraws what
	 * moved; anything else is laid out again once its cards are measured.
	 */
	show(graph: { nodes: Node[]; edges: Edge[] }, { shape = shapeOf(graph.nodes), refresh = refreshData }: { shape?: string; refresh?: (drawn: Node, fresh: Node) => Node } = {}) {
		// Read untracked: an effect that draws must not run again because it drew.
		const current = untrack(() => this.nodes);
		if (shape === this.#shape && current.length) {
			const fresh = new Map(graph.nodes.map((n) => [n.id, n]));
			const next = current.map((n) => {
				const f = fresh.get(n.id);
				return f ? refresh(n, f) : n;
			});
			if (next.some((n, i) => n !== current[i])) this.nodes = next;
		} else {
			this.#shape = shape;
			this.#laidOut = this.#laidOutShape = '';
			this.nodes = graph.nodes;
		}
		this.edges = graph.edges;
	}

	/** Nothing drawn. */
	clear() {
		this.#shape = this.#laidOut = this.#laidOutShape = '';
		this.nodes = [];
		this.edges = [];
	}

	/** Keeps card `from` where it is on screen once it is redrawn as `to`, as when a click opens or closes a box. */
	anchorOn(from: string, to: string) {
		const before = absolutePosition(this.nodes, from);
		this.#anchor = before ? { id: to, before, view: this.viewport } : null;
	}

	/** Fits the view after the next layout. */
	refit() {
		this.#refit = true;
	}

	/** Lays out what is drawn again and fits it, as a Reset does; what is still to be measured is laid out and fitted once it is. */
	async relayout() {
		await tick();
		if (!this.nodes.length) return;
		this.#refit = true;
		if (this.pending) return;
		this.#laidOut = '';
		this.#again++;
	}

	/** Pans, at the same zoom, so card `id` shows in a panel `size` when it would end up out of view, as when a side panel opens. */
	keepInView(id: string, size: { width: number; height: number }) {
		if (!this.setViewport || !this.fitted) return;
		const next = viewKeeping(this.nodes, id, this.viewport, size);
		if (next) this.setViewport(next);
	}

	#layOut() {
		this.nodes = this.#options.layout(this.nodes, this.edges);
		const held = this.#anchor;
		this.#anchor = null;
		tick().then(() =>
			requestAnimationFrame(() => {
				const after = held && absolutePosition(this.nodes, held.id);
				if (held && after && this.setViewport && this.fitted) {
					// The clicked card or box stays where it was, then comes whole into view: an opened folder can grow past the pane.
					const kept = anchoredViewport(held.view, held.before, after);
					const pane = this.pane?.();
					this.setViewport((pane && viewShowing(this.nodes, held.id, kept, pane)) ?? kept);
				}
				else if (this.fitted && this.#options.place?.()) this.#refit = false;
				else if (!this.fitted || this.#refit || this.#options.fitEachLayout) {
					this.#refit = false;
					this.fit?.({ duration: 0 });
				}
			})
		);
	}
}

/** Which cards are drawn in which boxes: the same shape keeps its layout. */
export const shapeOf = (nodes: readonly Node[]) => nodes.map((n) => `${n.id}@${n.parentId ?? ''}`).join(',');

const refreshData = (drawn: Node, fresh: Node) => (sameCardData(drawn.data, fresh.data) ? drawn : { ...drawn, data: fresh.data });

/**
 * Whether two cards' data say the same: each field the same value, or, for a plain object or array such as a
 * member's last run, the same fields. Graphs build every card's data afresh on each draw.
 */
export function sameCardData(a: Record<string, unknown>, b: Record<string, unknown>): boolean {
	const plain = (o: unknown): o is Record<string, unknown> => !!o && typeof o === 'object' && (Array.isArray(o) || Object.getPrototypeOf(o) === Object.prototype);
	const shallow = (x: Record<string, unknown>, y: Record<string, unknown>, deeper: boolean): boolean => {
		const keys = Object.keys(y);
		if (Object.keys(x).length !== keys.length) return false;
		for (const k of keys) {
			const [u, v] = [x[k], y[k]];
			if (u === v) continue;
			if (!deeper || !plain(u) || !plain(v) || Array.isArray(u) !== Array.isArray(v) || !shallow(u, v, false)) return false;
		}
		return true;
	};
	return shallow(a, b, true);
}
