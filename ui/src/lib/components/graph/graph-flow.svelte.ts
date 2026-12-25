// What every graph on the canvas does between its data and the screen: draw cards, let Svelte Flow measure
// them, lay them out, then keep the clicked card where it was on screen or fit the view. A component makes
// one `GraphFlow` while it starts, binds `GraphCanvas`'s nodes, edges and view to it, passes it as `flow`,
// and hands it each graph it draws with `show`. The canvas asks for the layout (`follow`), which runs in the
// layout worker, off the page's thread; a layout that fails throws inside the canvas, where the graph's error
// boundary catches it. A layout that moves cards moves them to their new places over a moment, the view with
// them, unless the person asked for less motion or there are too many cards to move smoothly.

import type { Edge, Node } from '@xyflow/svelte';
import type { ClassValue } from 'svelte/elements';
import { tick, untrack } from 'svelte';
import { absolutePosition, anchoredViewport, viewKeeping, viewShowing, type Viewport } from '@sqlstack/ui-kit/graph/fit';
import { placed, plainGraph, type LayoutRequest } from '@sqlstack/dagnet-ui/lineage/layout-request';
import type { LayoutAnswer, LayoutAsk } from '@sqlstack/dagnet-ui/lineage/layout.worker';
import LayoutWorker from '@sqlstack/dagnet-ui/lineage/layout.worker?worker';

/**
 * Whether the layout waits for Svelte Flow to measure a node: cards that size themselves by their content do;
 * a node the graph gives a width and height, such as a box or a member job's card, doesn't. Svelte Flow measures
 * only the cards in view on a large graph, so waiting for one it never draws would never lay the graph out.
 */
const measuredByFlow = (n: Node) => !(n.width && n.height);

/** How long cards take to move to their new places, and what they fade in or out over (`.entering`, `.fading`). */
export const MOTION_MS = 200;
/** The most cards a layout moves rather than places at once: each frame of the move redraws every card and edge. */
export const MOTION_MAX_CARDS = 150;
const easeOut = (t: number) => 1 - (1 - t) ** 3;
const lerp = (a: number, b: number, e: number) => a + (b - a) * e;
/** The same view, give or take rounding: within half a pixel and a thousandth of the zoom. */
const sameView = (a: Viewport, b: Viewport) => Math.abs(a.x - b.x) < 0.5 && Math.abs(a.y - b.y) < 0.5 && Math.abs(a.zoom - b.zoom) < a.zoom * 1e-3;
const reducedMotion = () => typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

export type GraphFlowOptions = {
	/** The layout the graph takes, as it stands when the graph is laid out. */
	layout: () => LayoutRequest;
	/** Fit the view after every layout, not only the first and those `refit` asks for. */
	fitEachLayout?: boolean;
	/** Lay out again when a card's measured height changes, such as a card showing more fields. */
	followHeights?: boolean;
	/** The page's own view for a shown graph's cards at these places, such as centred on a node a search found; null leaves the view to the graph. */
	place?: (nodes: readonly Node[]) => Viewport | null;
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
	/** The view a fit would take with the cards at given places, set by the canvas. */
	viewFor: ((nodes: readonly Node[]) => Viewport | null) | undefined;
	/** A layout is under way in the worker; the page keeps answering meanwhile. */
	laying = $state(false);

	/** What is drawn, by `show`, and what was last laid out: its shape, and with `followHeights` its cards' heights. */
	#shape = '';
	#laidOutShape = '';
	#laidOut = '';
	#refit = false;
	/** Asks the canvas to lay out what is drawn again, as a Reset does. */
	#again = $state(0);
	#anchor: { id: string; before: { x: number; y: number }; view: Viewport } | null = null;
	#options: GraphFlowOptions;
	/** The worker, made on the first layout; a layout asked for while another runs ends that one with it. */
	#worker: Worker | null = null;
	/** The last layout asked for: an answer to any earlier one is dropped. */
	#asked = 0;
	/** The last layout's error, thrown once where the canvas follows the graph. */
	#failed = $state<Error | null>(null);
	/** The graph's own edges, drawn once its layout answers; until then `edges` also holds the old ones in sight. */
	#edges: Edge[] = [];
	/** The frame a move of the cards to their new places runs in next. */
	#motion: number | null = null;
	/** Where a move takes the view, and whether a fit follows it, so a move cut short still ends there. */
	#heading: { view: Viewport | null; fit: boolean } | null = null;

	constructor(options: GraphFlowOptions) {
		this.#options = options;
	}

	/** Lays out what is drawn once its cards are measured; the canvas runs it in an effect of its own. */
	follow() {
		const failed = this.#failed;
		if (failed) {
			this.#failed = null;
			this.#laidOut = '';
			throw failed;
		}
		const nodes = this.nodes;
		void this.#again;
		if (!nodes.length) return;
		// The drawing before, kept in sight meanwhile, is not laid out.
		const cards = nodes.filter((n) => measuredByFlow(n) && !marked(n, LEAVING));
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
		// Untracked: an effect that draws must not run again because it drew, or because a layout it started answered.
		untrack(() => {
			const current = this.nodes;
			if (shape === this.#shape && current.length) {
				const fresh = new Map(graph.nodes.map((n) => [n.id, n]));
				const next = current.map((n) => {
					const f = fresh.get(n.id);
					if (!f) return n;
					// A card still waiting for its place stays hidden, whatever its refresh does to its class.
					const r = refresh(n, f);
					return r !== n && marked(n, UNPLACED) ? mark(r, UNPLACED) : r;
				});
				if (next.some((n, i) => n !== current[i])) this.nodes = next;
				this.#edges = graph.edges;
				this.edges = this.laying || this.pending ? edgesInSight(graph.edges, this.edges, this.nodes) : graph.edges;
			} else this.redraw(graph, shape);
		});
	}

	/**
	 * Draws `graph` and lays all of it out again, even the same cards. Until the layout answers, the cards drawn
	 * before stay in sight where they were, and new ones are drawn hidden (`inTransition`).
	 */
	redraw(graph: { nodes: Node[]; edges: Edge[] }, shape = shapeOf(graph.nodes)) {
		// With no cards there is no layout to wait for, so nothing drawn before stays in sight.
		if (!graph.nodes.length) return this.clear();
		untrack(() => {
			this.#halt();
			// A layout still running is for cards no longer drawn.
			if (this.laying) this.stop();
			this.#shape = shape;
			this.#laidOut = this.#laidOutShape = '';
			this.nodes = inTransition(graph.nodes, this.nodes);
			this.#edges = graph.edges;
			this.edges = edgesInSight(graph.edges, this.edges, this.nodes);
		});
	}

	/** Nothing drawn. */
	clear() {
		untrack(() => this.#halt());
		if (untrack(() => this.laying)) this.stop();
		this.#shape = this.#laidOut = this.#laidOutShape = '';
		this.nodes = [];
		this.edges = this.#edges = [];
	}

	/** Keeps card `from` where it is on screen once it is redrawn as `to`, as when a click opens or closes a box. */
	anchorOn(from: string, to: string) {
		const before = absolutePosition(this.nodes, from);
		this.#anchor = before ? { id: to, before, view: this.viewport } : null;
	}

	/** Fits the view after the next layout, instead of keeping a clicked card where it was. */
	refit() {
		this.#refit = true;
		this.#anchor = null;
	}

	/** Lays out what is drawn again and fits it, as a Reset does; what is still to be measured is laid out and fitted once it is. */
	async relayout() {
		await tick();
		if (!this.nodes.length) return;
		this.#refit = true;
		this.#anchor = null;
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

	/** Ends the worker, and any layout it is running, as the canvas goes. */
	stop() {
		this.#halt();
		this.#worker?.terminate();
		this.#worker = null;
		this.#asked++;
		this.laying = false;
	}

	#layOut() {
		// A layout still running is for cards no longer drawn: its worker ends, and a fresh one starts.
		if (this.laying) this.stop();
		this.#halt();
		const worker = (this.#worker ??= new LayoutWorker());
		const id = ++this.#asked;
		this.laying = true;
		worker.onmessage = ({ data }: MessageEvent<LayoutAnswer>) => {
			if (data.id !== this.#asked) return;
			this.laying = false;
			// Held until a layout answers: one that replaces this one keeps the card or box the user opened in view.
			const held = this.#anchor;
			this.#anchor = null;
			if ('error' in data) {
				this.#failed = new Error(data.error);
				return;
			}
			const from = this.nodes;
			let to: Node[];
			try {
				to = placed(from, data.nodes);
			} catch (error) {
				this.#failed = error instanceof Error ? error : new Error(String(error));
				return;
			}
			// The graph's own edges as the page has them now, such as lit or dimmed, and none of the drawing before.
			const own = new Set(this.#edges.map((e) => e.id));
			const edges = this.edges.filter((e) => own.has(e.id));
			if (this.fitted && this.setViewport && from.length <= MOTION_MAX_CARDS && !reducedMotion()) return this.#move(from, to, edges, held);
			this.nodes = to.map(shown);
			this.edges = edges.map(shown);
			// The view moves with the cards, so no frame shows the new layout at the old view.
			if (!this.#viewNow(held)) this.#settle(held);
		};
		worker.onerror = (event) => {
			if (id !== this.#asked) return;
			this.laying = false;
			this.#anchor = null;
			this.#failed = new Error(`The layout worker failed: ${event.message}`);
		};
		const ask: LayoutAsk = { id, request: this.#options.layout(), ...plainGraph(this.nodes.filter((n) => !marked(n, LEAVING)), this.#edges) };
		worker.postMessage(ask);
	}

	/**
	 * Moves the cards from where they are drawn (`from`) to where the layout put them (`to`) over `MOTION_MS`, and
	 * the view to where `#settle` would put it, in step: a card the person clicked stays where it was on screen
	 * throughout. A card new to the graph fades in where it lands, with its edges; one it no longer has fades out.
	 */
	#move(from: readonly Node[], to: readonly Node[], edges: readonly Edge[], held: { id: string; before: { x: number; y: number }; view: Viewport } | null) {
		const before = new Map(from.map((n) => [n.id, n]));
		type Place = { x: number; y: number; width?: number; height?: number };
		const starts = new Map<string, Place>();
		const ends = new Map<string, Place>();
		const arriving = new Set<string>();
		for (const n of to) {
			const b = before.get(n.id);
			if (!b || marked(b, UNPLACED)) {
				arriving.add(n.id);
				continue;
			}
			// A box grows from the card or box it was; a card measured by the flow keeps its size.
			const sized = n.width !== undefined && n.height !== undefined;
			const width = b.width ?? b.measured?.width;
			const height = b.height ?? b.measured?.height;
			starts.set(n.id, { ...b.position, ...(sized && width && height ? { width, height } : {}) });
			ends.set(n.id, { ...n.position, ...(sized ? { width: n.width, height: n.height } : {}) });
		}
		const leaving = from.filter((n) => marked(n, LEAVING)).map((n) => fading(n));
		const startOf = (n: Node): Node => {
			const { x, y, ...size } = starts.get(n.id)!;
			return { ...shown(n), position: { x, y }, ...size };
		};
		this.nodes = [...to.map((n) => (arriving.has(n.id) ? entering(shown(n)) : startOf(n))), ...leaving];
		this.edges = edges.map((e) => (arriving.has(e.source) || arriving.has(e.target) ? entering(shown(e)) : shown(e)));

		// Where the view goes: keeping the clicked card in place and its box in view, or fitting the new layout.
		const view0 = this.viewport;
		const after = held && absolutePosition(to, held.id);
		let view1: Viewport | null = null;
		let fitAfter = false;
		// The page's own view goes in step with the cards too, instead of a fit it would replace once they land.
		const own = after ? null : (this.#options.place?.(to) ?? null);
		if (held && after) {
			const kept = anchoredViewport(held.view, held.before, after);
			const pane = this.pane?.();
			view1 = (pane && viewShowing(to, held.id, kept, pane)) ?? kept;
		} else if (own) {
			this.#refit = false;
			view1 = own;
		} else if (this.#refit || this.#options.fitEachLayout) {
			this.#refit = false;
			view1 = this.viewFor?.(to) ?? null;
			fitAfter = !view1;
		}

		this.#heading = { view: view1, fit: fitAfter };
		// Every view the move set: one the view is not at, the person or the page moved it, and the move leaves it there.
		const sent: Viewport[] = [view0];
		const start = performance.now();
		const step = (now: number) => {
			// A frame time can be before the move began: the frame started before the layout answered.
			const t = Math.max(0, Math.min(1, (now - start) / MOTION_MS));
			const e = easeOut(t);
			this.nodes = this.nodes.map((n) => {
				const [s, f] = [starts.get(n.id), ends.get(n.id)];
				if (!s || !f) return n;
				const moved = { ...n, position: { x: lerp(s.x, f.x, e), y: lerp(s.y, f.y, e) } };
				if (s.width !== undefined && f.width !== undefined) Object.assign(moved, { width: lerp(s.width, f.width, e), height: lerp(s.height!, f.height!, e) });
				return moved;
			});
			if (view1 && !sent.some((v) => sameView(v, this.viewport))) view1 = this.#heading!.view = null;
			if (view1) {
				const v = { x: lerp(view0.x, view1.x, e), y: lerp(view0.y, view1.y, e), zoom: lerp(view0.zoom, view1.zoom, e) };
				sent.push(v);
				this.setViewport?.(v);
			}
			if (t < 1) {
				this.#motion = requestAnimationFrame(step);
				return;
			}
			this.#motion = null;
			this.#heading = null;
			this.#land();
			if (!fitAfter) return;
			// A fit the flow measures, once the cards are where they end.
			tick().then(() => requestAnimationFrame(() => this.fit?.({ duration: MOTION_MS })));
		};
		this.#motion = requestAnimationFrame(step);
	}

	/** Ends a move: what was fading out goes, what was fading in is shown, and the view goes where it was heading. */
	#halt() {
		if (this.#motion === null) return;
		cancelAnimationFrame(this.#motion);
		this.#motion = null;
		const heading = this.#heading;
		this.#heading = null;
		this.#land();
		if (heading?.view) this.setViewport?.(heading.view);
		// A fit the move was to measure once it ended is still due, after the next layout.
		if (heading?.fit) this.#refit = true;
	}

	#land() {
		this.nodes = this.nodes.filter((n) => !hasClass(n, FADING)).map(plain);
		this.edges = this.edges.filter((e) => !hasClass(e, FADING)).map(plain);
	}

	/**
	 * The view for the cards just laid out, set in the same step as them, as `#settle` would set it once they are
	 * drawn. False when it needs them drawn first: before the graph's first fit, or a fit of cards not yet measured.
	 */
	#viewNow(held: { id: string; before: { x: number; y: number }; view: Viewport } | null): boolean {
		if (!this.fitted || !this.setViewport) return false;
		const after = held && absolutePosition(this.nodes, held.id);
		if (held && after) {
			const kept = anchoredViewport(held.view, held.before, after);
			const pane = this.pane?.();
			this.setViewport((pane && viewShowing(this.nodes, held.id, kept, pane)) ?? kept);
			return true;
		}
		const own = this.#options.place?.(this.nodes);
		if (own) {
			this.#refit = false;
			this.setViewport(own);
			return true;
		}
		if (!this.#refit && !this.#options.fitEachLayout) return true;
		const view = this.viewFor?.(this.nodes);
		if (!view) return false;
		this.#refit = false;
		this.setViewport(view);
		return true;
	}

	/** After a layout: the clicked card stays where it was and the box it opened comes into view, or the view is placed or fitted. */
	#settle(held: { id: string; before: { x: number; y: number }; view: Viewport } | null) {
		tick().then(() =>
			requestAnimationFrame(() => {
				const after = held && absolutePosition(this.nodes, held.id);
				if (held && after && this.setViewport && this.fitted) {
					// The clicked card or box stays where it was, then comes whole into view: an opened folder can grow past the pane.
					const kept = anchoredViewport(held.view, held.before, after);
					const pane = this.pane?.();
					this.setViewport((pane && viewShowing(this.nodes, held.id, kept, pane)) ?? kept);
					return;
				}
				const own = this.fitted && this.setViewport ? this.#options.place?.(this.nodes) : null;
				if (own) {
					this.#refit = false;
					this.setViewport!(own);
				} else if (!this.fitted || this.#refit || this.#options.fitEachLayout) {
					this.#refit = false;
					this.fit?.({ duration: 0 });
				}
			})
		);
	}
}

/** Drawn hidden until the layout answers: a card or edge new to the graph. */
const UNPLACED = 'unplaced';
/** Kept in sight where it was, and not taken by the pointer, until the layout answers: a card the graph no longer has. */
const LEAVING = 'leaving';
type Mark = typeof UNPLACED | typeof LEAVING;
/** A marked card or edge has its own class, then the mark. */
const marked = (n: { class?: ClassValue }, mark: Mark) => Array.isArray(n.class) && n.class[1] === mark;
const mark = <T extends { class?: ClassValue }>(n: T, mark: Mark): T => (marked(n, mark) ? n : { ...n, class: [n.class, mark] });
/** A laid-out card or edge, shown with its own class. */
const shown = <T extends { class?: ClassValue }>(n: T): T => (marked(n, UNPLACED) ? { ...n, class: (n.class as ClassValue[])[0] } : n);

/** A card or edge fading in where a moving layout put it. */
const ENTERING = 'entering';
/** A card or edge the graph no longer has, fading out where it was while a layout moves the rest; it stays marked leaving. */
const FADING = 'fading';
type Motion = typeof ENTERING | typeof FADING;
/** A shown card or edge fading in: its own class, then the motion. */
const entering = <T extends { class?: ClassValue }>(n: T): T => ({ ...n, class: [n.class, ENTERING] });
/** A leaving card fading out: its own class and its mark, then the motion, so it stays marked leaving. */
const fading = <T extends { class?: ClassValue }>(n: T): T => ({ ...n, class: [...(n.class as ClassValue[]), FADING] });
const hasClass = (n: { class?: ClassValue }, motion: Motion) => Array.isArray(n.class) && n.class.at(-1) === motion;
/** Without the motion's class, once it ends. */
const plain = <T extends { class?: ClassValue }>(n: T): T => (hasClass(n, ENTERING) ? { ...n, class: (n.class as ClassValue[])[0] } : n);

/**
 * A new graph's cards while its layout runs, with the drawing before it kept in sight. A card drawn and placed
 * before, in the same box and inside cards that are kept too, keeps its place. A new card is drawn hidden, where
 * Svelte Flow still measures it. A card the graph no longer has stays where it was (`leaving`), in a box that
 * stays in sight too, until the layout answers.
 */
function inTransition(next: readonly Node[], current: readonly Node[]): Node[] {
	const was = new Map(current.map((n) => [n.id, n]));
	const inSight = new Set<string>();
	const kept = (n: Node) => !n.parentId || inSight.has(n.parentId);
	const nodes = next.map((n) => {
		const before = was.get(n.id);
		if (!before || marked(before, UNPLACED) || (before.parentId ?? '') !== (n.parentId ?? '') || !kept(n)) return mark(n, UNPLACED);
		inSight.add(n.id);
		return { ...n, position: before.position };
	});
	const drawn = new Set(next.map((n) => n.id));
	const leaving = current.filter((n) => {
		if (drawn.has(n.id) || marked(n, UNPLACED) || !kept(n)) return false;
		inSight.add(n.id);
		return true;
	});
	return [...nodes, ...leaving.map((n) => mark(n, LEAVING))];
}

/** The edges while a layout runs: a new one hidden while either end is, and an old one to a leaving card kept while both its ends are in sight. */
function edgesInSight(edges: readonly Edge[], before: readonly Edge[], nodes: readonly Node[]): Edge[] {
	const unplaced = new Set(nodes.filter((n) => marked(n, UNPLACED)).map((n) => n.id));
	const leaving = new Set(nodes.filter((n) => marked(n, LEAVING)).map((n) => n.id));
	if (!unplaced.size && !leaving.size) return edges as Edge[];
	const ids = new Set(edges.map((e) => e.id));
	const present = new Set(nodes.map((n) => n.id));
	const inSight = (id: string) => present.has(id) && !unplaced.has(id);
	const old = before.filter((e) => !ids.has(e.id) && !marked(e, UNPLACED) && (leaving.has(e.source) || leaving.has(e.target)) && inSight(e.source) && inSight(e.target));
	return [...edges.map((e) => (unplaced.has(e.source) || unplaced.has(e.target) ? mark(e, UNPLACED) : e)), ...old];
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
