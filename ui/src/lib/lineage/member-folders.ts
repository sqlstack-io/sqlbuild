// A job group's members by the folder of the file each is declared in, drawn as Lineage draws folders:
// a closed folder is one card, an open one a box around its members and subfolders. Pure.

import { folderTreeOf, type FolderTree } from './folder-graph';

/** A group of more members than this opens with its folders closed, as Lineage opens a large scope by folder. */
export const MEMBER_FOLDERS_CLOSED_ABOVE = 24;

/** The folder of a declaration such as `jobs/orders/daily.py:12`; empty for a file at the top or no file. */
export function declarationFolder(sourceFile: string | null | undefined): string {
	const path = (sourceFile ?? '').replace(/:\d+$/, '');
	const slash = path.lastIndexOf('/');
	return slash > 0 ? path.slice(0, slash) : '';
}

/**
 * The members' folders, by the folder each is declared in, drawn from the same tree as Lineage's folders.
 * Folders every member shares are opened, and a folder holding a single member draws that member's card
 * in its place, rather than a box or card around one job.
 */
export const memberFolderTree = (members: readonly string[], folderOf: (member: string) => string): FolderTree => folderTreeOf(members, folderOf, { openShared: true, inlineSingles: true });
