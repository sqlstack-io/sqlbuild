import type { Run } from '../runs';

/** How a run was built, as far as the Details panel shows it. */
export type DetailsProvenance = {
	snapshotId: string;
	snapshotGeneration: number;
	gitRevision: string | null;
	gitDirty: boolean;
	imageId: string | null;
	selection: string[];
	exclude: string[];
	command: string | null;
};

/** What an app adds to a run's Details panel: its links, its clock, its command grammar, and its tool's name and version. */
export type DetailsDrawerHost<P extends DetailsProvenance = DetailsProvenance> = {
	/** An app path as a link. */
	to: (path: string) => string;
	/** Now, in ms since the epoch, as the app's clock ticks it. */
	now: () => number;
	/** A command's pieces, as the app's grammar splits it. */
	units: (command: string) => string[];
	/** The command-line tool's name, which labels its version. */
	binary: string;
	/** The version of the tool that ran. */
	version: (provenance: P) => string;
	/** Why a variable's value is hidden, such as the permission it needs. */
	withheld: string;
	/** The last section's title. */
	queueTitle: string;
};

/** The run page's state, as far as the Details panel reads it. */
export type DetailsDrawerView<R extends Run = Run, P extends DetailsProvenance = DetailsProvenance> = {
	readonly detail: { run: R; parent: R | null; children: R[]; rerunOf: R | null; reruns: R[]; provenance: P | null; selection: string[] } | null;
	readonly showDetails: boolean;
	toggleDetails(): void;
};
